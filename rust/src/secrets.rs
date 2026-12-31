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
        r"sk-[A-Za-z0-9_-]{24,}|(AKIA|ASIA)[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{35}|xox[abprs]-[0-9A-Za-z-]{10,}|ATATT[A-Za-z0-9_=-]{20,}|",
        r"(sk|rk)_live_[A-Za-z0-9]{16,}|npm_[A-Za-z0-9]{30,}|ATTA[A-Za-z0-9]{32,}|hf_[A-Za-z0-9]{30,}|",
        r"eyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,})|",
        // Webhook addresses, which are their own password.
        r"hooks\.slack\.com/services/T[A-Za-z0-9]+/B[A-Za-z0-9]+/[A-Za-z0-9]{16,}|discord(app)?\.com/api/webhooks/[0-9]+/[A-Za-z0-9_-]{20,}|",
        r"webhook\.office\.com/webhookb2/[A-Za-z0-9@/_-]{20,}|",
        r#"(?i:authorization)["']?\s*[:=]\s*["']?(?i:bearer)\s+[A-Za-z0-9._~+/-]{16,}|"#,
        // A quoted value given to a password, secret, token or key; "$VAR", "<...>" and "{...}" do not count.
        r#"(?i:password|passwd|secret|token|api[_-]?key|access[_-]?key)(?i:_key)?["']?\s*(:=|=>|[:=])\s*["'][^"'\s$<{][^"'\s]{7,}["']|"#,
        // A password inside an address; "$VAR", "{...}" and "<...>" placeholders do not count.
        r#"[A-Za-z][A-Za-z0-9+.-]*://[^\s/:@'"]+:[^\s/@'"$<{][^\s/@'"]{2,}@"#,
    ))
    .expect("pattern")
});

/// A whole line giving such a name a value without quotes, as .env, YAML, INI and compose files
/// do; a diff's "+" or "-" may stand in front.
static UNQUOTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?m)^[+\- \t]*(export\s+)?([\w.-]*(?i:password|passwd|secret|token|api[_-]?key|access[_-]?key)[\w.-]*)",
        r#"[ \t]*[:=][ \t]*([^\s"'$<{}()\[\],;]{8,})[ \t\r]*(#.*)?$"#,
    ))
    .expect("pattern")
});

/// Told apart from code such as `token = self.token`, which names things instead of holding them.
fn unquoted(text: &str) -> bool {
    UNQUOTED.captures_iter(text).any(|found| {
        let (name, value) = (&found[2], &found[3]);
        // A path or an address says where something is.
        let place = value.starts_with(['/', '~']) || value.starts_with("./") || value.contains("://");
        let shouted = !name.contains(|c: char| c.is_ascii_lowercase());
        let mixed = value.contains(|c: char| c.is_ascii_digit() || "!@#%^&*+=".contains(c));
        !place && !value.bytes().all(|b| b.is_ascii_digit()) && (shouted || mixed)
    })
}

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
    CONTENT.is_match(text) || unquoted(text)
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
    fn finds_the_shapes_1_6_4_missed() {
        let fill = |prefix: &str, length: usize| format!("{prefix}{}", "a1B2".repeat(length / 4));
        let value = fill("", 24);
        for text in [
            format!("DB_PASSWORD={value}"),
            format!("+  POSTGRES_PASSWORD: {value}"),
            format!("- MYSQL_ROOT_PASSWORD={value}"),
            format!("export API_KEY={value}  # prod"),
            format!("password = {value}\r\nuser = x"),
            format!("private_token: {value}"),
            format!("apiKey: \"{value}\""),
            format!("api-key = '{value}'"),
            format!("ASIA{}", "A1B2".repeat(4)),
            fill("hf_", 32),
            format!("Authorization: Bearer {value}"),
            format!("https://hooks.slack.com/services/T000/B000/{value}"),
            format!("https://discord.com/api/webhooks/123/{value}"),
            format!("postgres://app:pa$w{{rd}}@db/x"),
        ] {
            assert!(content(&text), "{text}");
        }
        for text in [
            "token = self.token_value", "    password: String,", "secret: Option<&str>,", "let token = read_token();", "api_key = settings.api_key",
            "MAX_TOKENS=100000000", "TOKEN_URL=https://example.com/oauth", "SECRET_FILE=/run/secrets/db", "PASSWORD=${DB_PASSWORD}",
            "Authorization: Bearer <token>", "format!(\"Authorization: Bearer {key}\")", "postgres://app:{}@db/x", "if token == other_token",
        ] {
            assert!(!content(text), "{text}");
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
