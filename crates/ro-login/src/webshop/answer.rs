//! What the page does with the game's answer to a send (`ClinetSendWebShop`): the client calls
//! `ue.interface.withdrawStatus("{ID}|{text}|{code}")`, as on the official page. A script of its own, so
//! that it is there whatever the rest of the page does. A refusal ends the running send of several orders
//! with its reason; a success says nothing here: the send reads the orders box, which decides.

/// The handler: a text for each code of a refusal, none for 0 (sent). It adds to an `ue.interface` the browser gave and
/// never replaces it.
pub(super) const ANSWER_SCRIPT: &str = r"
var shopAnswers = {'0':'', '11':'answer_not_in_game', '12':'answer_no_room', '13':'answer_too_heavy'};
window.ue = window.ue || {};
ue.interface = ue.interface || {};
ue.interface.withdrawStatus=function (answer) {
  var parts = String(answer).split('|'), code = parts[parts.length - 1];
  if (shopAnswers[code] === '') { return; }
  shopSendRefused(parts[0], T[shopAnswers[code]] || T.answer_other);
};
";

#[cfg(test)]
mod tests {
    use super::super::texts::Lang;
    use super::*;

    #[test]
    fn every_answer_has_its_text() {
        let texts: serde_json::Value = serde_json::from_str(&Lang::Turkish.script()).unwrap();
        let keys: Vec<&str> = ANSWER_SCRIPT
            .split('\'')
            .filter(|part| part.starts_with("answer_"))
            .collect();
        assert_eq!(keys.len(), 3, "vacuum guard");
        for key in keys.into_iter().chain(["answer_other"]) {
            assert!(texts.get(key).is_some(), "{key}");
        }
    }
}
