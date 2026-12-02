//! The error commands return to the frontend, as its message

#[derive(Debug, thiserror::Error)]
pub(crate) enum SerError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("Failed to run '{program}': {source}")]
    SpawnFailed {
        program: String,
        source: std::io::Error,
    },
}
impl serde::Serialize for SerError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.to_string().as_ref())
    }
}
