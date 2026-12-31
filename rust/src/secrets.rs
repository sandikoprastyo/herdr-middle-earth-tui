//! What must never reach a model: secret files by their name, and known token shapes by content.
use regex_lite::Regex;
use std::sync::LazyLock;

static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)(^|/)(",
        r"\.env[^/]*|[^/]*\.env(\.[^/]*)?|[^/]*(secret|credential)[^/]*|\.?(secrets|credentials)/.*|sa/.*|",
        r"\.(npmrc|netrc|pypirc|pgpass|htpasswd|git-credentials)|_netrc|",
        r"id_(rsa|dsa|ecdsa|ed25519)[^/]*|kubeconfig[^/]*|\.kube/config|\.docker/config\.json|\.aws/config|",
        r"[^/]*service[-_]?account[^/]*\.json|appsettings(\.[^/]*)?\.json|application(-[^/]*)?\.(properties|ya?ml)|",
        r"[^/]*\.(pem|key|pfx|p12|jks|keystore|ppk|kdbx|tfvars(\.json)?|tfstate(\.backup)?)",
        r")$",
    ))
    .expect("pattern")
});

static CONTENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"-----BEGIN [A-Z ]*PRIVATE KEY( BLOCK)?-----|",
        r"\b(gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|glpat-[A-Za-z0-9_-]{20,}|pk_[0-9]{4,}_[A-Z0-9]{20,}|",
        r"sk-[A-Za-z0-9_-]{24,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{35}|xox[abprs]-[0-9A-Za-z-]{10,}|ATATT[A-Za-z0-9_=-]{20,}|",
        r"(sk|rk)_live_[A-Za-z0-9]{16,}|npm_[A-Za-z0-9]{30,}|ATTA[A-Za-z0-9]{32,}|",
        r"eyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,})|",
        // A quoted value given to a password, secret or token; "$VAR", "<...>" and "{...}" do not count.
        r#"(?i:password|passwd|secret|token)(?i:_key)?["']?\s*(:=|=>|[:=])\s*["'][^"'\s$<{][^"'\s]{7,}["']|"#,
        // A password inside an address; "$VAR" and "<...>" placeholders do not count.
        r#"[A-Za-z][A-Za-z0-9+.-]*://[^\s/:@'"]+:[^\s/@'"${}<>]{3,}@"#,
    ))
    .expect("pattern")
});

static KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-----BEGIN [A-Z ]*PRIVATE KEY( BLOCK)?-----").expect("pattern"));

/// A private key's first line. A key runs over many lines, and only this one gives it away, so
/// whole files and whole reports are checked for it.
pub fn key(text: &str) -> bool {
    KEY.is_match(text)
}

/// A path, with forward slashes, whose file is secret by its name.
pub fn file(path: &str) -> bool {
    NAME.is_match(path)
}

/// Text that carries something shaped like a key, token or password.
pub fn content(text: &str) -> bool {
    CONTENT.is_match(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_secret_files_by_name() {
        for path in [
            ".env", "a/.env.local", "prod.env", ".npmrc", "home/.netrc", ".pgpass", "id_rsa", ".ssh/id_ed25519", "app.keystore", "store.jks",
            "prod.tfvars", "terraform.tfstate", "kubeconfig", ".kube/config", "appsettings.Production.json", "src/application-prod.properties",
            "application.yml", "service-account.json", ".htpasswd", "server.pem", "my-secrets.txt", "sa/key.json", "secrets/prod.yaml",
            "app/credentials/db.txt", ".secrets/token",
        ] {
            assert!(file(path), "{path} must be skipped");
        }
        for path in ["src/app.ts", "README.md", "package.json", "environment.ts", "keyboard.rs", "tsconfig.json"] {
            assert!(!file(path), "{path} must be reviewed");
        }
    }

    #[test]
    fn skips_files_carrying_tokens() {
        // Put together here so this file holds nothing shaped like a real token.
        let fill = |prefix: &str, length: usize| format!("{prefix}{}", "A1".repeat(length / 2));
        for text in [
            format!("-----BEGIN RSA {} KEY-----", "PRIVATE"),
            fill("ghp_", 36),
            fill("glpat-", 20),
            fill("pk_12345_", 32),
            fill("sk-ant-", 40),
            fill("AKIA", 16),
            fill("sk_live_", 24),
            fill("npm_", 36),
            fill("ATTA", 60),
            format!("postgres://app:{}@db.internal/x", "hunter22"),
        ] {
            assert!(content(&format!("+send(\"{text}\")")), "{text}");
        }
        for (name, sign) in [("DB_PASSWORD", " = "), ("\"client_secret\"", ": "), ("SECRET_KEY", "="), ("apiToken", " := ")] {
            let text = format!("{name}{sign}\"{}\"", "hunter2-hunter2");
            assert!(content(&text), "{text}");
        }
        for text in [
            "let key = read_token();", "https://example.com/a@b", "postgres://app:${PASSWORD}@db/x", "sk-short", "git@github.com:a/b.git",
            "password = \"${DB_PASSWORD}\"", "token: \"<your-token>\"", "secret = \"short\"", "if password == \"\" {", "npm_config_registry",
        ] {
            assert!(!content(text), "{text}");
        }
    }
}
