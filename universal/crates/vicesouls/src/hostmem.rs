//! The emulator's memory pools, as the shared model code names them: every buffer here is an upload buffer.

#[derive(Clone, Copy, Debug)]
pub enum Pool {
    Upload,
}
