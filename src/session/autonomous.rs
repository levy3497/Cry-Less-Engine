//! Unattended playback: the commanded run, with a clock as the only client.
use super::{Control, Op, Session};
use crate::{
    game::{Clock, MAX_BATCH},
    scene::{Result, error},
};
use serde_json::{Value, json};
use std::{ffi::OsString, path::PathBuf, time::Instant};

pub(super) struct Options {
    pub project: PathBuf,
    pub headless: bool,
    pub backend: Option<&'static str>,
}

pub(super) fn parse(args: &[OsString]) -> Result<Options> {
    let invalid = || {
        error(
            "invalid_config",
            "Unknown, repeated, missing or invalid option",
            "Run cryless game auto|play --project DIR [--backend vulkan|dx12]; only auto takes --headless",
        )
    };
    let (mut project, mut headless, mut backend) = (None, false, None);
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--project") if project.is_none() => {
                project = Some(PathBuf::from(args.next().ok_or_else(invalid)?));
            }
            Some("--headless") if !headless => headless = true,
            Some("--backend") if backend.is_none() => {
                backend = Some(match args.next().and_then(|v| v.to_str()) {
                    Some("vulkan") => "vulkan",
                    Some("dx12") if cfg!(windows) => "dx12",
                    _ => return Err(invalid()),
                });
            }
            _ => return Err(invalid()),
        }
    }
    if headless && backend.is_some() {
        return Err(invalid());
    }
    Ok(Options {
        project: project.ok_or_else(invalid)?,
        headless,
        backend,
    })
}

fn not_playable(cause: &str) -> serde_json::Value {
    error(
        "invalid_project",
        cause,
        "Declare a startup snapshot; game auto also needs a program duration",
    )
}

/// Opens a project and names its startup scene.
pub(super) fn open(
    project: PathBuf,
    backend: Option<&'static str>,
) -> Result<(Session, String, String)> {
    let mut session = Session {
        root: project,
        ..Session::default()
    };
    session.live.backend = backend;
    session.open()?;
    let project_id = session.project.clone().unwrap_or_default();
    let scene_id = match &session.live.state {
        Some(state) => state.id.clone(),
        None => return Err(not_playable("Project has no startup scene")),
    };
    Ok((session, project_id, scene_id))
}

pub(super) fn start(
    session: &mut Session,
    project: &str,
    scene: &str,
    headless: bool,
) -> Result<()> {
    session.dispatch(Op::Start {
        project_id: project.into(),
        scene_id: scene.into(),
        control: Some(Control::Commanded),
        walk: None,
        headless,
        width: None,
        height: None,
        fullscreen: false,
    })?;
    Ok(())
}

/// Plays the project's startup scene until its declared duration and returns.
pub fn run(args: &[OsString]) -> Result<String> {
    let options = parse(args)?;
    let headless = options.headless;
    let (mut session, project_id, scene_id) = open(options.project, options.backend)?;
    let duration = session
        .live
        .state
        .as_ref()
        .and_then(|s| s.program.as_ref())
        .and_then(|p| p.duration)
        .ok_or_else(|| not_playable("Startup scene has no duration"))?;
    start(&mut session, &project_id, &scene_id, headless)?;

    let mut clock = Clock::default();
    let mut last = Instant::now();
    loop {
        let game = session.live.game.as_ref().expect("commanded run");
        if game.finished() {
            break;
        }
        let steps = if headless {
            MAX_BATCH
        } else {
            session.live.pump(session.events.as_mut().unwrap())?;
            let now = Instant::now();
            let steps = clock.steps(now - last);
            last = now;
            steps
        };
        if steps > 0 {
            session.live.game.as_mut().unwrap().elapse(steps)?;
            session.live.present_game();
            // A scene without a duration would never end an unattended run.
            if session.follow_scene()?
                && session
                    .live
                    .rendered_state()
                    .and_then(|s| s.program.as_ref()?.duration)
                    .is_none()
            {
                break;
            }
        }
    }
    // Show the final state before closing. A hidden window cannot present it.
    if session
        .live
        .renderer
        .as_ref()
        .is_some_and(|r| !r.suspended())
    {
        session.live.next(session.events.as_mut().unwrap(), None)?;
    }
    let game = session.live.game.as_ref().expect("commanded run");
    let data: Value = json!({
        "project_id": project_id,
        "scene_id": scene_id,
        "duration": duration,
        "step": game.tick(),
        "status": game.report("commanded")["outcome"],
        "headless": headless,
        "frames": session.live.frame,
    });
    session.live.stop_normally();
    Ok(json!({"schema":1,"ok":true,"data":data}).to_string())
}
