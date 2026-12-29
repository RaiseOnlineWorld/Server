//! The page's own styles and script: purchases, the cart, gifts and the orders box through `fetch`,
//! the send of orders into the game through the browser bridge (`ue.interface.broadcast`,
//! `re-premium.md` B9). Names and messages arrive escaped from the server; the script's own texts are
//! the object `T` ([`super::texts`]).

/// The styles of a page without the official ones.
pub(super) const FALLBACK_STYLES: &str = "body{background:#050505;color:#ddd;font-family:sans-serif}\
.imodal-container,.btu-prompt-container{display:none;position:fixed;top:0;left:0;right:0;bottom:0;background:rgba(0,0,0,.8);z-index:99}\
.imodal-container.show,.btu-prompt-container.show{display:block}\
.imodal-box,.btu-prompt-box{margin:60px auto;max-width:720px;background:#151515;padding:16px}\
.tabs{list-style:none;display:flex}.cart-table td{padding:4px 8px}.disabled{opacity:.4}.gift-input{display:block;width:100%}";

/// Our own additions after the official styles: the icons, the message line, the notes of a gift.
pub(super) const OWN_STYLES: &str = ".ico{display:inline-flex}\
.ico svg{width:1em;height:1em;fill:none;stroke:currentColor;stroke-width:1.6;stroke-linecap:round;stroke-linejoin:round}\
.cart-table .cash-icon,.cart-table .acp-icon,.cart-table .goldbar-icon{display:inline-block;vertical-align:middle}\
.imodal-title{gap:8px}.no-products{grid-column:1/-1;padding:60px 20px;text-align:center;color:#aaa}\
.btn-gift{display:inline-flex;padding:8px 12px;border-radius:8px;background:#fbbf66;color:#000}\
.cart-table .remove{cursor:pointer}\
.rn-popular-actions a{display:inline-flex}.favorite-btn.active svg,.rn-fav-btn.active svg{fill:currentColor}\
.rn-current-price s{margin-right:4px;font-size:10px;color:#aaa}.rn-sidebar-title h3{text-transform:uppercase}\
.gift-note{color:#aaa;font-size:11px}\
.gift-message{color:#aaa;font-size:11px;font-style:italic;white-space:normal;overflow-wrap:anywhere;border-left:2px solid #555;padding-left:8px}\
#shop-prompt{z-index:6000}\
.shop-message{position:fixed;left:16px;bottom:16px;color:#fff;background:#333;border-radius:8px;padding:10px 14px;display:none;z-index:7000}";

/// Our own script. A call the server cut off (408) counts as no answer: a purchase may still have
/// gone through, so its text points to the orders box (re-review R2-M-1). One purchase at a time.
/// A purchase and a gift carry a random request key (P9-614, [`super::requests`]); the same purchase
/// asked again after no answer carries the same key, so the server never pays it twice.
///
/// Chosen orders are sent **one after the other**: the game carries out one exchange of a character at a
/// time and refuses the next while one waits for its commit. After each the script reads the box until
/// it shows the order as gone, and stops at the first that still waits (a full bag, another class), like
/// the official page. A refusal the game answers with ends it at once ([`super::answer`]). The safety is not here: the server delivers an order once, whoever sends it.
pub(super) const SCRIPT: &str = r##"
var shopToken = document.querySelector('meta[name="token"]').getAttribute('content');
var shopLang = document.documentElement.lang;
var shopPaying = false, shopSending = null;
var shopList = [], shopLines = [], shopTab = 'waiting', shopTicks = {orders: {}, cart: {}};
var shopGift = null, shopPromptDone = null, shopSayTimer = 0, shopRequest = null;
var SEND_WAIT_MS = 700, SEND_READS = 4;

function shopAll(type) { return Array.prototype.slice.call(document.querySelectorAll('[data-type="' + type + '"]')); }
function shopWrite(type, text) { shopAll(type).forEach(function (e) { e.textContent = text; }); }
function shopRows(type, html) { shopAll(type).forEach(function (e) { e.innerHTML = html; }); }
function shopEnable(type, on) { shopAll(type).forEach(function (e) { e.classList.toggle('disabled', !on); }); }
function shopFill(text, values) { return text.replace(/\{(\d)\}/g, function (all, at) { return values[at]; }); }
function shopIcon(name) { return '<i class="ico"><svg><use href="#i-' + name + '"/></svg></i>'; }
function shopSay(text) {
  var line = document.getElementById('shop-message');
  line.textContent = text;
  line.style.display = 'block';
  clearTimeout(shopSayTimer);
  shopSayTimer = setTimeout(function () { line.style.display = 'none'; }, 6000);
}

function shopPost(action, body) {
  return fetch('/ajax/' + action, {method: 'POST', headers: {'token': shopToken, 'lang': shopLang, 'content-type': 'application/json'}, body: JSON.stringify(body || {})})
    .then(function (r) { if (r.status === 408) { throw new Error('timeout'); } return r.json(); });
}
function shopAsk(action, body, done) {
  shopPost(action, body).then(function (r) {
    if (r.message) { shopSay(r.message); }
    if (r.type === 'success') { done(r); } else if (action === 'cart/update') { shopCart(); }
  }).catch(function () { shopSay(T.no_answer); });
}
function shopKey() {
  var bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  return Array.prototype.map.call(bytes, function (b) { return (b < 16 ? '0' : '') + b.toString(16); }).join('');
}
function shopPay(action, body, done) {
  if (shopPaying) { return; }
  shopPaying = true;
  if (action === 'buy' || action === 'gift') {
    var asked = action + JSON.stringify(body);
    if (!shopRequest || shopRequest.asked !== asked) { shopRequest = {asked: asked, key: shopKey()}; }
    body.request = shopRequest.key;
  }
  shopPost(action, body).then(function (r) {
    shopPaying = false;
    shopRequest = null;
    shopSay(r.message);
    shopBalance(r);
    if (r.type === 'success') { done(r); } else if (action === 'cart/buy') { shopCart(); }
  }).catch(function () {
    shopPaying = false;
    shopSay(action === 'orders/gift' ? T.gift_unconfirmed : T.unconfirmed);
  });
}
function shopBalance(r) { if (r.balance !== undefined && r.balance !== null) { shopWrite('balance', r.balance); } }

function shopShow(id) { shopClose(); document.getElementById(id).classList.add('show'); }
function shopClose() { ['orders', 'cart', 'send-gift'].forEach(function (id) { document.getElementById(id).classList.remove('show'); }); }
function shopPrompt(title, text, done) {
  shopWrite('prompt-title', title);
  shopWrite('prompt-text', text);
  shopWrite('prompt-yes', title);
  shopAll('prompt-yes').forEach(function (e) { e.style.display = done ? '' : 'none'; });
  shopPromptDone = done;
  document.getElementById('shop-prompt').classList.add('show');
}
function shopPromptClose() { shopPromptDone = null; document.getElementById('shop-prompt').classList.remove('show'); }
function shopPromptYes() { var done = shopPromptDone; shopPromptClose(); if (done) { done(); } }

function shopBuy(el) {
  var d = el.dataset;
  shopPrompt(T.buy, shopFill(T.buy_question, [d.name, d.price]), function () {
    shopPay('buy', {id: parseInt(d.id, 10)}, function () { shopOrders('waiting'); });
  });
}

function shopFavourite(el) {
  var id = parseInt(el.dataset.id, 10), marked = !el.classList.contains('active');
  shopAsk('favourite', {id: id, marked: marked}, function (r) {
    document.querySelectorAll('[data-type="favorite"][data-id="' + r.id + '"]').forEach(function (heart) { heart.classList.toggle('active', r.marked); });
  });
}

function shopTickable(list) {
  if (list === 'cart') { return shopLines.map(function (l) { return l.id; }); }
  return shopTab === 'waiting' ? shopWaiting().map(function (o) { return o.order; }) : [];
}
function shopTicked(list) { return shopTickable(list).filter(function (id) { return shopTicks[list][id]; }); }
function shopTick(el) { shopTicks[el.dataset.list][el.value] = el.checked; shopCounts(); }
function shopTickAll(el) {
  var list = el.dataset.list;
  shopTickable(list).forEach(function (id) {
    shopTicks[list][id] = el.checked;
    document.getElementById(list + '-' + id).checked = el.checked;
  });
  shopCounts();
}
function shopTickBox(list, id) {
  var name = list + '-' + id;
  return '<div class="checkbox-item"><input type="checkbox" id="' + name + '" data-list="' + list + '" value="' + id + '" onchange="shopTick(this)"' + (shopTicks[list][id] ? ' checked' : '') + '><label class="lbl" for="' + name + '"></label></div>';
}
function shopCounts() {
  ['orders', 'cart'].forEach(function (list) {
    var all = document.getElementById(list + '-all'), ticked = shopTicked(list).length;
    if (all) { all.checked = ticked > 0 && ticked === shopTickable(list).length; }
  });
  var orders = shopTicked('orders').length, lines = shopTicked('cart').length;
  shopWrite('send-count', orders);
  shopEnable('send-chosen', orders > 0 && !shopSending);
  shopEnable('cart-delete', lines > 0);
  shopEnable('cart-buy', lines > 0);
}

function shopHead(titles) { return '<tr>' + titles.map(function (t) { return '<th>' + t + '</th>'; }).join('') + '</tr>'; }
function shopEmpty(icon, title, text) { return '<tr><td colspan="6"><div class="empty-state"><div class="empty-state-icon">' + shopIcon(icon) + '</div><div class="empty-state-title">' + title + '</div><div class="empty-state-desc">' + text + '</div></div></td></tr>'; }
function shopImage(o) { return o.image ? '<img src="/images/' + o.image + '" alt="">' : ''; }
function shopPrice(value, icon) { return value === null ? '-' : '<span class="cash">' + value + ' <i class="' + icon + '"></i></span>'; }
function shopTime(seconds) {
  if (seconds === null) { return '-'; }
  var at = new Date(seconds * 1000), two = function (n) { return (n < 10 ? '0' : '') + n; };
  return two(at.getDate()) + '.' + two(at.getMonth() + 1) + '.' + at.getFullYear() + ' ' + two(at.getHours()) + ':' + two(at.getMinutes());
}

function shopCartAdd(el) { shopAsk('cart/add', {id: parseInt(el.dataset.id, 10)}, shopCartDraw); }
function shopCart() { shopAsk('cart', {}, function (r) { shopCartDraw(r); shopShow('cart'); }); }
function shopCartDraw(r) {
  shopLines = r.lines;
  shopRows('ajax-cart', r.lines.map(function (l) {
    var step = function (to, name, icon) { return '<a href="javascript:;" title="' + name + '" onclick="shopCartSet(' + l.id + ',' + to + ')">' + shopIcon(icon) + '</a>'; };
    return '<tr><td>' + shopTickBox('cart', l.id) + '</td><td><div class="product-name">' + shopImage(l) + '<span>' + l.name + '</span></div></td>' +
      '<td><div class="qty">' + step(l.quantity - 1, T.less, 'minus') + '<input type="number" min="1" max="20" value="' + l.quantity + '" onchange="shopCartSet(' + l.id + ',this.value)">' + step(l.quantity + 1, T.more, 'plus') + '</div></td>' +
      '<td>' + shopPrice(l.price, 'cash-icon') + '</td><td>' + shopPrice(l.total, 'cash-icon') + '</td>' +
      '<td><a href="javascript:;" class="remove" title="' + T.remove + '" onclick="shopCartRemove(' + l.id + ')">' + shopIcon('bin') + '</a></td></tr>';
  }).join('') || shopEmpty('cart', T.no_cart, T.no_cart_text));
  shopWrite('cart-quantity', r.quantity);
  shopWrite('cart-total-price', r.total);
  shopCounts();
}
function shopCartSet(id, value) { shopAsk('cart/update', {id: id, quantity: Math.min(20, Math.max(1, parseInt(value, 10) || 1))}, shopCartDraw); }
function shopCartRemove(id) { shopAsk('cart/delete', {ids: [id]}, shopCartDraw); }
function shopCartDelete() { var ids = shopTicked('cart'); if (ids.length) { shopAsk('cart/delete', {ids: ids}, shopCartDraw); } }
function shopCartBuy() {
  var ids = shopTicked('cart');
  if (!ids.length) { return; }
  var total = shopLines.reduce(function (sum, l) { return ids.indexOf(l.id) < 0 ? sum : sum + l.total; }, 0);
  shopPrompt(T.buy, shopFill(T.cart_question, [total]), function () {
    shopPay('cart/buy', {ids: ids, total: total}, function (r) { shopTicks.cart = {}; shopCartDraw(r); shopOrders('waiting'); });
  });
}

function shopWaiting() { return shopList.filter(function (o) { return !o.delivered && o.secret; }); }
function shopOrders(tab) { shopAsk('orders', {}, function (r) { shopTab = tab; shopOrdersTake(r); shopShow('orders'); }); }
function shopTabOpen(el) { shopTab = el.dataset.tab; shopOrdersDraw(); }
function shopOrdersTake(r) {
  shopList = r.orders;
  shopBalance(r);
  shopWrite('premium', r.premium_days);
  shopOrdersDraw();
}
function shopOrderName(o) {
  var from = o.gift && !o.gift.sent ? '<div class="gift-note">' + T.gift_from + ' ' + o.gift.character + '</div>' + (o.gift.message ? '<div class="gift-message">' + o.gift.message + '</div>' : '') : '';
  return '<td><div class="product-name">' + shopImage(o) + '<div><span>' + o.name + '</span>' + from + '</div></div></td>';
}
function shopOrdersDraw() {
  var waiting = shopWaiting(), head, rows;
  if (shopTab === 'gifts') {
    head = ['#', T.title, T.recipient, T.note, T.date];
    rows = shopList.filter(function (o) { return o.gift && o.gift.sent; }).map(function (o) {
      return '<tr><td><div class="product-name">' + shopImage(o) + '</div></td><td>' + o.name + '</td><td>' + o.gift.character + '</td><td><div class="gift-message">' + (o.gift.message || '') + '</div>' + (o.refused ? '<div class="gift-note">' + T.refused + '</div>' : '') + '</td><td>' + shopTime(o.gift.given_at === null ? o.ordered_at : o.gift.given_at) + '</td></tr>';
    });
  } else if (shopTab === 'history') {
    head = [T.product, T.price, T.withdrawn, T.gift, T.date];
    rows = shopList.filter(function (o) { return o.delivered; }).map(function (o) {
      return '<tr>' + shopOrderName(o) + '<td>' + shopPrice(o.price, o.icon) + '</td><td>' + shopTime(o.delivered_at) + '</td><td>-</td><td>' + shopTime(o.ordered_at) + '</td></tr>';
    });
  } else {
    var all = '<div class="checkbox-item"><input type="checkbox" id="orders-all" data-list="orders" onchange="shopTickAll(this)"><label class="lbl" for="orders-all"></label></div>';
    head = [all, T.product, T.price, T.withdrawn, T.gift, T.date];
    rows = waiting.map(function (o) {
      var give = o.giftable ? '<a href="javascript:;" class="btn-gift" title="' + T.give + '" onclick="shopOrderGift(' + o.order + ')">' + shopIcon('gift') + '</a>' : (o.refusable ? '<a href="javascript:;" class="btn-gift" title="' + T.refuse + '" onclick="shopRefuse(' + o.order + ')">' + T.refuse + '</a>' : '-');
      return '<tr><td>' + shopTickBox('orders', o.order) + '</td>' + shopOrderName(o) + '<td>' + shopPrice(o.price, o.icon) + '</td><td>-</td><td>' + give + '</td><td>' + shopTime(o.ordered_at) + '</td></tr>';
    });
  }
  shopRows('orders-head', shopHead(head));
  shopRows('ajax-orders', rows.join('') || shopEmpty('inbox', T.no_orders, T.no_orders_text));
  document.querySelectorAll('[data-tab]').forEach(function (a) { a.classList.toggle('active', a.dataset.tab === shopTab); });
  shopAll('total-order').forEach(function (e) {
    e.textContent = waiting.length;
    if (e.classList.contains('badge')) { e.style.display = waiting.length ? '' : 'none'; }
  });
  shopCounts();
}

function shopGiftShow(gift, title) { shopGift = gift; shopWrite('gift-product', title); shopShow('send-gift'); }
function shopGiftOpen(el) { var d = el.dataset; shopGiftShow({action: 'gift', body: {id: parseInt(d.id, 10)}}, d.name + ' (' + d.price + ')'); }
function shopOrderGift(order) {
  if (shopSending) { return; }
  var shown = document.createElement('span'), o = shopWaiting().filter(function (w) { return w.order === order; })[0];
  if (!o) { return; }
  shown.innerHTML = o.name;
  shopGiftShow({action: 'orders/gift', body: {order: order}}, shown.textContent);
  if (shopWaiting().some(function (w) { return w.premium === order; })) { shopSay(T.gift_premium); }
}
function shopRefuse(order) {
  if (shopSending) { return; }
  shopPrompt(T.refuse, T.refuse_question, function () { shopAsk('gift/refuse', {order: order}, function () { shopOrders('waiting'); }); });
}
function shopGiftSend() {
  var name = document.getElementById('gift_name'), message = document.getElementById('gift_message'), gift = shopGift;
  if (!gift) { return; }
  if (!name.value.trim()) { shopSay(T.gift_no_name); return; }
  shopPrompt(T.give, shopFill(T.gift_question, [name.value]), function () {
    var body = {name: name.value, message: message.value};
    Object.keys(gift.body).forEach(function (key) { body[key] = gift.body[key]; });
    shopPay(gift.action, body, function () { name.value = ''; message.value = ''; shopGift = null; shopOrders('gifts'); });
  });
}

function shopBridged() { return typeof ue === 'object' && ue.interface && typeof ue.interface.broadcast === 'function'; }
function shopSendChosen() {
  if (shopSending || shopPaying) { return; }
  var ids = shopTicked('orders'), chosen = shopWaiting().filter(function (o) { return ids.indexOf(o.order) >= 0; });
  if (!chosen.length) { return; }
  if (!shopBridged()) { shopSay(T.open_in_game); return; }
  shopSending = {chosen: chosen, at: 0};
  shopSendOne(shopSending);
}
function shopSendOne(run) {
  var o = run.chosen[run.at];
  if (!o) { shopSendEnd(shopFill(T.sent, [run.at])); return; }
  shopCounts();
  shopSay(shopFill(T.sending, [run.at + 1, run.chosen.length]));
  ue.interface.broadcast('gameinventory', JSON.stringify({ID: String(o.order), HASH: o.hash, SECRET: o.secret}));
  shopSendRead(run, 1);
}
function shopSendRead(run, read) {
  setTimeout(function () {
    if (shopSending !== run) { return; }
    shopPost('orders', {}).then(function (r) {
      if (shopSending !== run) { return; }
      if (r.type !== 'success') { shopSendEnd(shopFill(T.send_unknown, [run.at])); return; }
      shopOrdersTake(r);
      var order = run.chosen[run.at].order;
      if (!shopWaiting().some(function (o) { return o.order === order; })) { run.at += 1; shopSendOne(run); return; }
      if (read < SEND_READS) { shopSendRead(run, read + 1); return; }
      shopSendStop(run, T.send_reason);
    }).catch(function () { if (shopSending === run) { shopSendEnd(shopFill(T.send_unknown, [run.at])); } });
  }, SEND_WAIT_MS);
}
function shopSendStop(run, reason) {
  var waits = run.chosen.length - run.at;
  var shown = document.createElement('span');
  shown.innerHTML = run.chosen[run.at].name;
  var text = shopFill(T.send_stopped, [run.at, waits, shown.textContent, reason]);
  shopSendEnd(text);
  shopPrompt(T.send_failed, text, null);
}
function shopSendEnd(text) { shopSending = null; shopCounts(); shopSay(text); }
function shopSendRefused(order, reason) {
  var run = shopSending;
  if (!run) { shopSay(reason); return; }
  if (String(run.chosen[run.at].order) === order) { shopSendStop(run, reason); }
}
"##;

#[cfg(test)]
mod tests {
    use super::super::page::render;
    use super::super::page::tests::{product, view};
    use super::super::texts::Lang;
    use super::*;

    /// Every handler the page's markup and the script's own rows name exists once.
    #[test]
    fn every_handler_the_page_names_is_a_function_of_the_script() {
        let product = product();
        let page = render(&view(&[&product], Lang::English));
        let mut named = 0;
        for event in ["onclick=\"", "onchange=\"", "oninput=\""] {
            for part in page.split(event).skip(1) {
                let call = part.split('(').next().unwrap_or_default();
                assert!(call.starts_with("shop"), "{call}");
                let definition = format!("function {call}(");
                assert_eq!(SCRIPT.matches(&definition).count(), 1, "{call}");
                named += 1;
            }
        }
        assert!(named >= 20, "vacuum guard: {named}");
    }

    /// Every text and icon the script names is there, and every text is used.
    #[test]
    fn the_script_uses_the_texts_and_icons_that_exist() {
        let texts: serde_json::Value = serde_json::from_str(&Lang::English.script()).unwrap();
        let whole = [SCRIPT, super::super::answer::ANSWER_SCRIPT].concat();
        let mut used = std::collections::BTreeSet::new();
        for part in whole.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.')) {
            if let Some(key) = part.strip_prefix("T.") {
                assert!(texts.get(key).is_some(), "{key}");
                used.insert(key);
            }
        }
        // The answers' texts are named by their code (`answer`), but for the last.
        let by_code = texts.as_object().unwrap().keys();
        let by_code = by_code.filter(|k| k.starts_with("answer_") && *k != "answer_other");
        assert_eq!(
            used.len() + by_code.count(),
            texts.as_object().unwrap().len()
        );
        for call in ["shopIcon('", "shopEmpty('", "T.less, '", "T.more, '"] {
            assert!(SCRIPT.contains(call), "vacuum guard: {call}");
            for part in SCRIPT.split(call).skip(1) {
                let name = part.split('\'').next().unwrap_or_default();
                assert!(super::super::icons::has(name), "{name}");
            }
        }
    }

    /// Re-review R2-M-1: the request timeout's answer is JSON as well, so only its status says that
    /// the purchase was not refused.
    #[test]
    fn a_call_cut_off_by_the_timeout_is_no_answer() {
        let at = |text: &str| SCRIPT.find(text).unwrap_or_else(|| panic!("{text}"));
        let status = at("if (r.status === 408) { throw new Error('timeout'); }");
        assert!(status < at("return r.json();"), "before the body is read");
    }

    /// P9-614: a purchase and a gift carry a request key; it is dropped with an answer and kept when none
    /// came, so the same purchase asked again sends the same key.
    #[test]
    fn a_purchase_asked_again_after_no_answer_sends_the_same_key() {
        let pay = SCRIPT
            .split("function shopPay(")
            .nth(1)
            .and_then(|rest| rest.split("\nfunction ").next())
            .unwrap();
        let at = |text: &str| pay.find(text).unwrap_or_else(|| panic!("{text}"));
        assert!(
            at("action === 'buy' || action === 'gift'") < at("body.request = shopRequest.key;")
        );
        assert!(
            at("shopRequest.asked !== asked") < at("shopRequest = {asked: asked, key: shopKey()}")
        );
        assert!(at("body.request = shopRequest.key;") < at("shopPost(action, body)"));
        let (answered, unanswered) = pay.split_at(at(".catch("));
        assert!(
            answered.contains("shopRequest = null;"),
            "dropped with an answer"
        );
        assert!(
            !unanswered.contains("shopRequest = null;"),
            "kept without one"
        );
        assert!(SCRIPT.contains("crypto.getRandomValues(bytes)"));
    }

    /// The reads while orders are sent stay below the account's call limit.
    #[test]
    fn sending_many_orders_stays_below_the_call_limit() {
        use super::super::calls::{CALL_WINDOW, CALLS_PER_WINDOW};
        let wait: u128 = SCRIPT
            .split("SEND_WAIT_MS = ")
            .nth(1)
            .and_then(|rest| rest.split(',').next())
            .and_then(|ms| ms.parse().ok())
            .unwrap();
        assert!(CALL_WINDOW.as_millis() / wait < u128::from(CALLS_PER_WINDOW));
    }
}
