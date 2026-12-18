//! The wire form of the problem a graph's config was read with, sent with the
//! graph's metadata by the desktop app's `load_graph` and by the browser core
//! (one serializer, I-12).
use serde::Serialize;
use tine_store::ConfigState;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConfigProblem {
    #[cfg_attr(feature = "ts", ts(type = "\"config-read\""))]
    kind: &'static str,
    message: String,
}

/// The read problem of `config`, if it has one. O(1), no disk access.
pub fn config_problem(config: &ConfigState) -> Option<ConfigProblem> {
    (config.problem.as_ref()).map(|error| ConfigProblem {
        kind: "config-read",
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_problem_uses_the_config_read_token() {
        let root = tempfile::tempdir().unwrap();
        let config_path = root.path().join("logseq/config.edn");
        std::fs::create_dir_all(config_path.parent().unwrap()).unwrap();
        std::fs::write(config_path, b"\xff").unwrap();
        let (_store, _, config) = tine_store::Store::open(root.path(), Default::default()).unwrap();
        let message = config.problem.as_ref().unwrap().to_string();
        let problem = config_problem(&config).unwrap();
        assert_eq!(
            serde_json::to_value(problem).unwrap(),
            serde_json::json!({
                "kind": "config-read", "message": message
            })
        );
    }
}
