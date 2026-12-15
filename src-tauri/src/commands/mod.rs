mod attribution;
mod claude_relocate;
mod conversations;
mod cursor;
mod ingestion;
mod instruction;
mod io;
mod push;
mod quota;
mod quota_hook;
mod remote_server;
mod report;
mod session_carry;
mod session_trash;
mod settings;
mod terminal;
mod usage;
mod work_notes;

pub use attribution::*;
pub use claude_relocate::*;
pub use conversations::*;
pub use cursor::*;
pub use ingestion::*;
pub use instruction::*;
pub use io::*;
pub use push::*;
pub use quota::*;
pub use quota_hook::*;
pub use remote_server::*;
pub use report::*;
pub use session_carry::*;
pub use session_trash::*;
pub use settings::*;
pub use terminal::*;
pub use usage::*;
pub use work_notes::*;

#[tauri::command]
pub fn ping() -> String {
    "pong".to_string()
}
