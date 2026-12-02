use chrono::{Duration, Utc};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::model::{ErrorEventRequest, Scope};

pub const ERROR_RETENTION_DAYS: i64 = 30;
const MAX_EVENT_ID: usize = 128;
const MAX_TYPE: usize = 256;
const MAX_MESSAGE: usize = 16 * 1024;
const MAX_STACK: usize = 64 * 1024;
const MAX_CONTEXT: usize = 16 * 1024;
const MAX_META: usize = 256;

pub fn generate_token() -> String {
    format!("obs_{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn validate_event(request: &ErrorEventRequest) -> Result<(), String> {
    if request.event_id.is_empty() || request.event_id.len() > MAX_EVENT_ID {
        return Err(format!("event_id wajib 1..{MAX_EVENT_ID} karakter"));
    }
    if request.error_type.trim().is_empty() || request.error_type.len() > MAX_TYPE {
        return Err(format!("error_type wajib 1..{MAX_TYPE} karakter"));
    }
    if request.message.trim().is_empty() || request.message.len() > MAX_MESSAGE {
        return Err(format!("message wajib 1..{MAX_MESSAGE} byte"));
    }
    for (field, value, max) in [
        ("stacktrace", request.stacktrace.as_deref(), MAX_STACK),
        ("release", request.release.as_deref(), MAX_META),
        ("trace_id", request.trace_id.as_deref(), MAX_META),
        ("request_id", request.request_id.as_deref(), MAX_META),
    ] {
        if value.is_some_and(|value| value.len() > max) {
            return Err(format!("{field} melebihi {max} byte"));
        }
    }
    for (field, value) in [
        ("context", request.context.as_ref()),
        ("breadcrumbs", request.breadcrumbs.as_ref()),
    ] {
        if let Some(value) = value {
            let size = serde_json::to_vec(value)
                .map(|bytes| bytes.len())
                .unwrap_or(0);
            if size > MAX_CONTEXT {
                return Err(format!("{field} melebihi {MAX_CONTEXT} byte"));
            }
        }
    }
    let now = Utc::now();
    if request.occurred_at > now + Duration::minutes(5) {
        return Err("occurred_at berada terlalu jauh di masa depan".into());
    }
    if request.occurred_at < now - Duration::days(ERROR_RETENTION_DAYS) {
        return Err("occurred_at sudah di luar retensi error".into());
    }
    Ok(())
}

pub fn fingerprint(
    scope: &Scope,
    error_type: &str,
    stacktrace: Option<&str>,
    message: &str,
) -> String {
    let mut basis = format!(
        "{}/{}/{}/{}",
        scope.project_id, scope.environment, scope.service_id, error_type
    );
    if let Some(stacktrace) = stacktrace {
        let frames = important_frames(stacktrace);
        if !frames.is_empty() {
            basis.push('|');
            basis.push_str(&frames.join("|"));
        } else {
            basis.push('|');
            basis.push_str(&normalize_text(message));
        }
    } else {
        basis.push('|');
        basis.push_str(&normalize_text(message));
    }
    let mut hasher = Sha256::new();
    hasher.update(basis.as_bytes());
    hex::encode(hasher.finalize())
}

fn important_frames(stacktrace: &str) -> Vec<String> {
    stacktrace
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| {
            !line.starts_with("Error")
                && !line.starts_with("Caused by")
                && !line.starts_with("Traceback")
        })
        .filter(|line| {
            line.contains(" at ")
                || line.contains(".rs:")
                || line.contains(".js:")
                || line.contains(".ts:")
                || line.contains(".py:")
                || line.contains(".go:")
                || line.contains("File \"")
        })
        .take(5)
        .map(normalize_frame)
        .collect()
}

fn normalize_frame(line: &str) -> String {
    let before_location = line.split(" (").next().unwrap_or(line);
    normalize_text(before_location)
}

fn normalize_text(value: &str) -> String {
    let mut output = String::with_capacity(value.len().min(240));
    let mut previous_replaced = false;
    for character in value.to_lowercase().chars() {
        let replaced = character.is_ascii_digit();
        if replaced {
            if !previous_replaced {
                output.push('#');
            }
        } else {
            output.push(character);
        }
        previous_replaced = replaced;
        if output.len() >= 240 {
            break;
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope() -> Scope {
        Scope {
            project_id: "p".into(),
            environment: "production".into(),
            service_id: "api".into(),
        }
    }

    #[test]
    fn token_hash_is_stable_and_not_plain() {
        let token = generate_token();
        assert!(token.starts_with("obs_"));
        assert_eq!(hash_token(&token), hash_token(&token));
        assert_ne!(hash_token(&token), token);
    }

    #[test]
    fn fingerprint_ignores_line_numbers() {
        let a = fingerprint(
            &scope(),
            "DatabaseTimeout",
            Some("at db::query (src/db.rs:12:4)\nat api (src/main.rs:8:1)"),
            "timeout 123",
        );
        let b = fingerprint(
            &scope(),
            "DatabaseTimeout",
            Some("at db::query (src/db.rs:99:4)\nat api (src/main.rs:18:1)"),
            "timeout 456",
        );
        assert_eq!(a, b);
    }

    #[test]
    fn different_services_have_different_fingerprints() {
        let mut other = scope();
        other.service_id = "worker".into();
        assert_ne!(
            fingerprint(&scope(), "Error", None, "timeout"),
            fingerprint(&other, "Error", None, "timeout")
        );
    }
}
