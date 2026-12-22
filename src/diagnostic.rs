use serde_json::{Value, json};
#[derive(Debug)]
pub enum EngineError {
    InvalidSteps,
    UnknownAction,
    Condition,
    Transition,
    InvalidProgram,
}
impl From<EngineError> for Value {
    fn from(err: EngineError) -> Self {
        let (code, cause) = match err {
            EngineError::InvalidSteps => ("invalid_steps", "Use 1..120 steps"),
            EngineError::UnknownAction => ("unknown_action", "No such action in this project"),
            EngineError::Condition => ("action_blocked", "Required signal is inactive"),
            EngineError::Transition => (
                "action_blocked",
                "Too many clip transitions are still mixing",
            ),
            EngineError::InvalidProgram => (
                "invalid_program",
                "Invalid action, binding or entity reference",
            ),
        };
        json!({"code":code,"cause":cause,"action":"Check project.capabilities and current game.state"})
    }
}
