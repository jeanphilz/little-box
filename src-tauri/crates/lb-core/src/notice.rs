//! Notifications of the other applications, as the capsule tells them: what
//! they say, and the buttons that answer them.

use serde::Serialize;

/// What a button of a call does; the others say it themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Plain,
    Answer,
    /// It answers with the camera.
    Video,
    Decline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Action {
    pub label: String,
    pub role: Role,
    /// Its place among the buttons of the notification.
    pub at: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Notice {
    pub id: u32,
    /// Name of the application.
    pub app: String,
    pub title: String,
    pub text: String,
    pub actions: Vec<Action>,
    /// Somebody calls: it stays until there is an answer.
    pub call: bool,
}

/// Words of the buttons that take a call, or that refuse it, in the languages
/// that the applications are most often in. Whole words, without accents.
const ANSWER: [&str; 20] = [
    "accept",
    "answer",
    "accepter",
    "repondre",
    "decrocher",
    "aceptar",
    "contestar",
    "responder",
    "atender",
    "aceitar",
    "annehmen",
    "antworten",
    "accetta",
    "rispondi",
    "accepteren",
    "beantwoorden",
    "قبول",
    "رد",
    "الرد",
    "إجابة",
];
const DECLINE: [&str; 23] = [
    "decline",
    "reject",
    "ignore",
    "hang",
    "end",
    "refuser",
    "rejeter",
    "ignorer",
    "raccrocher",
    "rechazar",
    "colgar",
    "ignorar",
    "recusar",
    "rejeitar",
    "desligar",
    "ablehnen",
    "auflegen",
    "rifiuta",
    "ignora",
    "weigeren",
    "رفض",
    "تجاهل",
    "إنهاء",
];

fn says(label: &str, words: &[&str]) -> bool {
    let label = crate::search::fold(label);
    label
        .split(|letter: char| !letter.is_alphanumeric())
        .any(|word| words.iter().any(|known| crate::search::fold(known) == word))
}

/// The buttons, and whether it is a call. `pressing`: Windows leaves it on the
/// screen until it is answered, which it does for a call, but for a reminder too:
/// a call can both be taken and refused.
pub fn sort(labels: Vec<(usize, String)>, pressing: bool) -> (Vec<Action>, bool) {
    let role = |label: &str| {
        if says(label, &DECLINE) {
            Role::Decline
        } else if says(label, &ANSWER) {
            if says(label, &["video", "camera", "فيديو"]) {
                Role::Video
            } else {
                Role::Answer
            }
        } else {
            Role::Plain
        }
    };
    let mut actions: Vec<Action> = labels
        .into_iter()
        .map(|(at, label)| Action {
            role: role(&label),
            label,
            at,
        })
        .collect();
    let has = |wanted: &[Role]| actions.iter().any(|action| wanted.contains(&action.role));
    let call = pressing && has(&[Role::Decline]) && has(&[Role::Answer, Role::Video]);
    if call {
        // Refused on one side, taken on the other, whatever their order was.
        actions.retain(|action| action.role != Role::Plain);
        actions.sort_by_key(|action| action.role != Role::Decline);
    } else {
        for action in &mut actions {
            action.role = Role::Plain;
        }
    }
    (actions, call)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(all: &[&str]) -> Vec<(usize, String)> {
        all.iter()
            .map(|label| label.to_string())
            .enumerate()
            .collect()
    }

    #[test]
    fn a_call_is_taken_or_refused() {
        let (actions, call) = sort(labels(&["Accepter", "Refuser"]), true);
        assert!(call);
        let roles: Vec<_> = actions.iter().map(|one| (one.role, one.at)).collect();
        assert_eq!(roles, [(Role::Decline, 1), (Role::Answer, 0)]);

        let (actions, call) = sort(
            labels(&[
                "Accept with video",
                "Accept with audio",
                "Decline call",
                "Message",
            ]),
            true,
        );
        assert!(call);
        let roles: Vec<_> = actions.iter().map(|one| one.role).collect();
        assert_eq!(roles, [Role::Decline, Role::Video, Role::Answer]);
        assert!(sort(labels(&["Répondre", "Raccrocher"]), true).1);
    }

    #[test]
    fn a_message_or_a_reminder_is_not_a_call() {
        // A message can be answered too, but it does not wait on the screen.
        let (actions, call) = sort(labels(&["Répondre", "Ignorer"]), false);
        assert!(!call && actions.iter().all(|one| one.role == Role::Plain));
        assert!(!sort(labels(&["Snooze", "Dismiss"]), true).1);
        // A meeting that starts can be joined: nobody calls.
        assert!(!sort(labels(&["Join", "Dismiss"]), true).1);
        // "Endorse" is not "end".
        assert!(!sort(labels(&["Endorse", "Answer"]), true).1);
    }
}
