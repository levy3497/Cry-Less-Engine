//! Bounded asynchronous GPU timestamp readback for up to two render passes.
use std::{
    io::Write,
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};
use wgpu::*;

const SLOTS: usize = 3;
const MAX_PASSES: u32 = 2;
// Render pass pairs followed by an optional texture-copy pair.
const QUERIES: u32 = MAX_PASSES * 2 + 2;
const BYTES: u64 = QUERIES as u64 * QUERY_SIZE as u64;

pub(super) fn requested_features(opt_in: bool, available: Features) -> Features {
    if !opt_in || !available.contains(Features::TIMESTAMP_QUERY) {
        return Features::empty();
    }
    let mut requested = Features::TIMESTAMP_QUERY;
    if available.contains(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS) {
        requested |= Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    }
    requested
}

#[derive(Debug, PartialEq)]
pub(super) struct GpuSample {
    pub run: u64,
    pub slot: usize,
    pub frame: u32,
    pub pass_ns: Vec<u64>,
    pub copy_ns: Option<u64>,
    pub copy_timing_enabled: bool,
    pub ticks: Vec<u64>,
    pub period_ns: f64,
}

struct Diagnostic {
    run: u64,
    slot: usize,
    frame: u32,
    reason: &'static str,
    ticks: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Free,
    Reserved,
    Mapping {
        generation: u64,
        frame: u32,
        passes: u32,
        copy_timed: bool,
    },
}

struct Slot {
    resolve: Buffer,
    readback: Buffer,
    state: State,
}

type Completion = (usize, u64, Result<(), BufferAsyncError>);
enum Output {
    Sample(GpuSample, u64),
    Diagnostic(Diagnostic),
    Summary(u64, u64, usize),
    Flush(mpsc::Sender<()>),
}

fn sink() -> Option<&'static mpsc::SyncSender<Output>> {
    static SINK: OnceLock<Option<mpsc::SyncSender<Output>>> = OnceLock::new();
    SINK.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Output>(256);
        std::thread::Builder::new().name("gpu-timestamp-output".into()).spawn(move || {
            for message in rx {
                match message {
                    Output::Sample(sample, dropped) => {
                        let record = serde_json::json!({"kind":"gpu_timestamps", "run":sample.run,
                            "frame":sample.frame, "slot":sample.slot, "pass_ns":sample.pass_ns,
                            "copy_ns":sample.copy_ns, "copy_timing_enabled":sample.copy_timing_enabled,
                            "ticks":sample.ticks, "period_ns":sample.period_ns, "dropped_before":dropped});
                        if writeln!(std::io::stderr().lock(), "{record}").is_err() { break; }
                    }
                    Output::Flush(ack) => { let _ = ack.send(()); }
                    Output::Diagnostic(d) => {
                        let record = serde_json::json!({"kind":"gpu_timestamps_discard", "run":d.run,
                            "frame":d.frame, "slot":d.slot, "reason":d.reason, "ticks":d.ticks});
                        if writeln!(std::io::stderr().lock(), "{record}").is_err() { break; }
                    }
                    Output::Summary(run, dropped, pending) => {
                        let record = serde_json::json!({"kind":"gpu_timestamps_end", "run":run,
                            "dropped_before":dropped, "pending_cancelled":pending});
                        if writeln!(std::io::stderr().lock(), "{record}").is_err() { break; }
                    }
                }
            }
        }).ok()?;
        Some(tx)
    }).as_ref()
}

pub(super) struct GpuTiming {
    queries: QuerySet,
    slots: Vec<Slot>,
    next: usize,
    generation: u64,
    enabled: bool,
    period_ns: f64,
    tx: mpsc::Sender<Completion>,
    rx: mpsc::Receiver<Completion>,
    dropped: u64,
    run: u64,
    diagnostics: Vec<Diagnostic>,
    copy_timing_enabled: bool,
}

impl GpuTiming {
    pub fn new(
        device: &Device,
        queue: &Queue,
        enabled: bool,
        copy_timing_enabled: bool,
        profile_run: Option<u64>,
    ) -> Option<Self> {
        if !enabled {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        static RUN: AtomicU64 = AtomicU64::new(1);
        let slots = (0..SLOTS)
            .map(|_| Slot {
                resolve: device.create_buffer(&BufferDescriptor {
                    label: Some("GPU query resolve"),
                    size: BYTES,
                    usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }),
                readback: device.create_buffer(&BufferDescriptor {
                    label: Some("GPU timestamp readback"),
                    size: BYTES,
                    usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                state: State::Free,
            })
            .collect();
        Some(Self {
            queries: device.create_query_set(&QuerySetDescriptor {
                label: Some("GPU timestamps"),
                ty: QueryType::Timestamp,
                count: SLOTS as u32 * QUERIES,
            }),
            slots,
            next: 0,
            generation: 1,
            enabled: true,
            period_ns: f64::from(queue.get_timestamp_period()),
            tx,
            rx,
            dropped: 0,
            diagnostics: Vec::new(),
            copy_timing_enabled,
            run: profile_run.unwrap_or_else(|| RUN.fetch_add(1, Ordering::Relaxed)),
        })
    }

    pub fn begin_frame(&mut self) -> Option<(usize, u32)> {
        if !self.enabled {
            return None;
        }
        let states: Vec<_> = self.slots.iter().map(|s| s.state).collect();
        if let Some(i) = free_slot(&states, self.next) {
            self.slots[i].state = State::Reserved;
            self.next = (i + 1) % SLOTS;
            Some((i, i as u32 * QUERIES))
        } else {
            self.dropped = self.dropped.saturating_add(1);
            None
        }
    }

    pub fn query_set(&self) -> &QuerySet {
        &self.queries
    }

    pub fn copy_timing_enabled(&self) -> bool {
        self.copy_timing_enabled
    }

    /// Encode after all timestamp writes and before submitting the encoder.
    pub fn resolve(
        &mut self,
        encoder: &mut CommandEncoder,
        slot: usize,
        passes: u32,
        copy_timed: bool,
    ) {
        assert!(passes > 0 && passes <= MAX_PASSES);
        assert_eq!(self.slots[slot].state, State::Reserved);
        let start = slot as u32 * QUERIES;
        let count = query_count(passes, copy_timed);
        encoder.resolve_query_set(
            &self.queries,
            start..start + count,
            &self.slots[slot].resolve,
            0,
        );
        encoder.copy_buffer_to_buffer(
            &self.slots[slot].resolve,
            0,
            &self.slots[slot].readback,
            0,
            u64::from(count) * u64::from(QUERY_SIZE),
        );
    }

    /// Call only after queue.submit. Mapping remains pending until GPU completion.
    pub fn submitted(&mut self, slot: usize, frame: u32, passes: u32, copy_timed: bool) {
        assert_eq!(self.slots[slot].state, State::Reserved);
        let generation = self.generation;
        self.slots[slot].state = State::Mapping {
            generation,
            frame,
            passes,
            copy_timed,
        };
        let tx = self.tx.clone();
        self.slots[slot]
            .readback
            .slice(..u64::from(query_count(passes, copy_timed)) * u64::from(QUERY_SIZE))
            .map_async(MapMode::Read, move |result| {
                let _ = tx.send((slot, generation, result));
            });
    }

    pub fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if let State::Mapping { frame, .. } = slot.state {
                slot.readback.unmap();
                self.dropped = self.dropped.saturating_add(1);
                self.diagnostics.push(Diagnostic {
                    run: self.run,
                    slot: i,
                    frame,
                    reason: "cancelled",
                    ticks: Vec::new(),
                });
            }
            slot.state = State::Free;
        }
        while self.rx.try_recv().is_ok() {}
    }

    pub fn device_lost(&mut self) {
        self.enabled = false;
        self.cancel();
    }

    pub fn poll_ready(&mut self, device: &Device) -> Vec<GpuSample> {
        if device.poll(PollType::Poll).is_err() {
            self.device_lost();
            return Vec::new();
        }
        let mut output = Vec::new();
        while let Ok((i, generation, result)) = self.rx.try_recv() {
            // Old callbacks must never free or unmap a newer use of the slot.
            let Some((frame, passes, copy_timed)) =
                complete_slot(&mut self.slots[i].state, generation, self.generation)
            else {
                continue;
            };
            if result.is_err() {
                self.dropped = self.dropped.saturating_add(1);
                self.diagnostics.push(Diagnostic {
                    run: self.run,
                    slot: i,
                    frame,
                    reason: "map",
                    ticks: Vec::new(),
                });
                continue;
            }
            let count = query_count(passes, copy_timed);
            let Ok(view) = self.slots[i]
                .readback
                .slice(..u64::from(count) * u64::from(QUERY_SIZE))
                .get_mapped_range()
            else {
                self.slots[i].readback.unmap();
                self.dropped = self.dropped.saturating_add(1);
                self.diagnostics.push(Diagnostic {
                    run: self.run,
                    slot: i,
                    frame,
                    reason: "view",
                    ticks: Vec::new(),
                });
                continue;
            };
            let values: Vec<u64> = view[..count as usize * QUERY_SIZE as usize]
                .as_chunks::<8>()
                .0
                .iter()
                .map(|bytes| u64::from_le_bytes(*bytes))
                .collect();
            drop(view);
            self.slots[i].readback.unmap();
            let mut all_ns = durations(&values, self.period_ns);
            if all_ns.contains(&0) {
                self.dropped = self.dropped.saturating_add(1);
                self.diagnostics.push(Diagnostic {
                    run: self.run,
                    slot: i,
                    frame,
                    reason: "zero",
                    ticks: values,
                });
                continue;
            }
            let copy_ns = if copy_timed { all_ns.pop() } else { None };
            output.push(GpuSample {
                run: self.run,
                slot: i,
                frame,
                pass_ns: all_ns,
                copy_ns,
                copy_timing_enabled: self.copy_timing_enabled,
                ticks: values,
                period_ns: self.period_ns,
            });
        }
        output
    }

    pub fn take_dropped(&mut self) -> u64 {
        std::mem::take(&mut self.dropped)
    }

    /// Keep stderr and slow consumers off the render thread.
    pub fn output(&mut self, device: &Device) {
        let sink = sink();
        let samples = self.poll_ready(device);
        if let Some(tx) = sink {
            for diagnostic in self.diagnostics.drain(..) {
                let _ = tx.try_send(Output::Diagnostic(diagnostic));
            }
        } else {
            self.diagnostics.clear();
        }
        for sample in samples {
            let dropped = self.take_dropped();
            match sink.map(|tx| tx.try_send(Output::Sample(sample, dropped))) {
                Some(Ok(())) => {}
                _ => self.dropped = self.dropped.saturating_add(dropped).saturating_add(1),
            }
        }
    }

    /// Finite scene completion only. The normal frame path always uses Poll.
    pub fn finish(&mut self, device: &Device) {
        if !self.enabled {
            return;
        }
        let _ = device.poll(PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_millis(250)),
        });
        self.output(device);
        let pending = self
            .slots
            .iter()
            .filter(|slot| slot.state != State::Free)
            .count();
        self.cancel();
        if let Some(tx) = sink() {
            for diagnostic in self.diagnostics.drain(..) {
                let _ = tx.try_send(Output::Diagnostic(diagnostic));
            }
            let _ = tx.try_send(Output::Summary(self.run, self.dropped, pending));
            let (ack, received) = mpsc::channel();
            if tx.try_send(Output::Flush(ack)).is_ok() {
                let _ = received.recv_timeout(Duration::from_millis(250));
            }
        }
        self.enabled = false;
    }
}

fn free_slot(states: &[State], next: usize) -> Option<usize> {
    (0..states.len())
        .map(|offset| (next + offset) % states.len())
        .find(|&i| states[i] == State::Free)
}

fn query_count(passes: u32, copy_timed: bool) -> u32 {
    passes * 2 + u32::from(copy_timed) * 2
}

fn complete_slot(
    state: &mut State,
    callback_generation: u64,
    generation: u64,
) -> Option<(u32, u32, bool)> {
    match *state {
        State::Mapping {
            generation: expected,
            frame,
            passes,
            copy_timed,
        } if expected == callback_generation && expected == generation => {
            *state = State::Free;
            Some((frame, passes, copy_timed))
        }
        _ => None,
    }
}

impl Drop for GpuTiming {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn durations(values: &[u64], period: f64) -> Vec<u64> {
    values
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (pair[1].wrapping_sub(pair[0]) as f64 * period).round() as u64)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_selection_requires_opt_in_and_base_timestamp_support() {
        let base = Features::TIMESTAMP_QUERY;
        let copy = Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        assert_eq!(requested_features(false, base | copy), Features::empty());
        assert_eq!(
            requested_features(true, Features::empty()),
            Features::empty()
        );
        assert_eq!(requested_features(true, copy), Features::empty());
        assert_eq!(requested_features(true, base), base);
        assert_eq!(requested_features(true, base | copy), base | copy);
    }

    #[test]
    fn ring_skips_pending_and_drops_when_full() {
        let mut states = [State::Reserved; SLOTS];
        assert_eq!(free_slot(&states, 1), None);
        states[0] = State::Free;
        assert_eq!(free_slot(&states, 1), Some(0));
        states[1] = State::Mapping {
            generation: 1,
            frame: 4,
            passes: 2,
            copy_timed: true,
        };
        assert_eq!(free_slot(&states, 1), Some(0));
    }

    #[test]
    fn per_pass_conversion_handles_wrap() {
        assert_eq!(durations(&[u64::MAX - 1, 2, 100, 106], 2.5), vec![10, 15]);
    }

    #[test]
    fn query_ranges_do_not_overlap() {
        for i in 0..SLOTS {
            let start = i as u32 * QUERIES;
            assert!(start + query_count(MAX_PASSES, true) <= (i as u32 + 1) * QUERIES);
        }
    }

    #[test]
    fn copy_pair_follows_render_passes_only_when_enabled() {
        assert_eq!(query_count(1, false), 2);
        assert_eq!(query_count(1, true), 4);
        assert_eq!(query_count(2, false), 4);
        assert_eq!(query_count(2, true), 6);
        let mut state = State::Mapping {
            generation: 3,
            frame: 8,
            passes: 2,
            copy_timed: true,
        };
        assert_eq!(complete_slot(&mut state, 3, 3), Some((8, 2, true)));
    }

    #[test]
    fn stale_completion_does_not_match_new_mapping() {
        let mut state = State::Mapping {
            generation: 9,
            frame: 2,
            passes: 1,
            copy_timed: false,
        };
        assert_eq!(complete_slot(&mut state, 8, 9), None);
        assert!(matches!(state, State::Mapping { generation: 9, .. }));
        assert_eq!(complete_slot(&mut state, 9, 9), Some((2, 1, false)));
        assert_eq!(state, State::Free);
        assert_eq!(complete_slot(&mut state, 9, 9), None);
    }
}
