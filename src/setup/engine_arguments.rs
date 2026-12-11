pub struct EngineArguments {
    pub no_vr: bool,
    pub server_url: String,
}
impl Default for EngineArguments {
    fn default() -> Self {
        Self {
            no_vr: false,
            server_url: "178.128.158.197:5000".to_string(),
        }
    }
}
impl EngineArguments {
    pub fn from(args: &[String]) -> Self {
        let mut engine_arguments = Self::default();

        for arg in args {
            if arg.starts_with("--no-vr") {
                engine_arguments.set_no_vr(true);
            } else if let Some(stripped) = arg.strip_prefix("--server=") {
                engine_arguments.set_server_url(stripped.to_string());
            }
        }

        engine_arguments
    }

    pub fn set_no_vr(&mut self, no_vr: bool) {
        self.no_vr = no_vr;

        if no_vr {
            println!("Running desktop mode");
        } else {
            println!("Running VR mode");
        }
    }
    pub fn set_server_url(&mut self, server_url: String) {
        self.server_url = server_url;
        println!("Custom server set to: {}", self.server_url);
    }
}

#[cfg(test)]
mod tests {
    use super::EngineArguments;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn defaults_are_used_when_no_arguments_are_provided() {
        let parsed = EngineArguments::from(&args(&["caevern"]));

        assert!(!parsed.no_vr);
        assert_eq!(parsed.server_url, "178.128.158.197:5000");
    }

    #[test]
    fn parses_no_vr_and_server_arguments() {
        let parsed =
            EngineArguments::from(&args(&["caevern", "--no-vr", "--server=localhost:5000"]));

        assert!(parsed.no_vr);
        assert_eq!(parsed.server_url, "localhost:5000");
    }

    #[test]
    fn ignores_unknown_arguments() {
        let parsed = EngineArguments::from(&args(&["caevern", "--debug", "--server"]));

        assert!(!parsed.no_vr);
        assert_eq!(parsed.server_url, "178.128.158.197:5000");
    }

    #[test]
    fn last_server_argument_wins() {
        let parsed = EngineArguments::from(&args(&[
            "caevern",
            "--server=first.example:5000",
            "--server=second.example:5000",
        ]));

        assert_eq!(parsed.server_url, "second.example:5000");
    }
}
