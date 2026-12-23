//! The page's windows, with the class names of the official shop's: "my purchases", the cart, the gift
//! form and the question before something is paid. The script ([`super::script`]) fills them.

use super::ShopWallet;
use super::cart_routes::GIFT_MESSAGE_CHARS;
use super::page::PageView;
use super::texts::PageTexts;

/// The longest character name (K97), the bound of the gift form's field.
const MAX_NAME_CHARS: usize = 20;

/// A window with its title; `body` follows the title line.
fn window(id: &str, title: &str, body: &str) -> String {
    format!(
        r#"<div id="{id}" class="imodal-container"><div class="imodal-box">
<div class="imodal-box-header"><h3 class="imodal-title"><span>{title}</span> <a href="javascript:;" class="close" onclick="shopClose()">&times;</a></h3></div>
<div class="imodal-box-body">{body}</div></div></div>"#
    )
}

/// The tick box in a table's head that ticks every line of `list`.
fn tick_all(list: &str) -> String {
    format!(
        r#"<div class="checkbox-item"><input type="checkbox" id="{list}-all" data-list="{list}" onchange="shopTickAll(this)"><label class="lbl" for="{list}-all"></label></div>"#
    )
}

fn balance_bar(texts: &PageTexts, cash: i64) -> String {
    format!(
        r#"<div class="balance-bar"><span class="key">{}: </span><span class="value"><span data-type="balance">{cash}</span> <i class="cash-icon"></i></span></div>"#,
        texts.balance
    )
}

/// "My purchases": one window with the waiting orders, the history and the gifts sent. The official
/// one has a fourth tab for bought Cash, which has no system here.
pub(super) fn orders_window(texts: &PageTexts, wallet: ShopWallet) -> String {
    let tab = |tab: &str, title: &str| {
        format!(
            r#"<li><a href="javascript:;" data-tab="{tab}" onclick="shopTabOpen(this)">{title}</a></li>"#
        )
    };
    let waiting = format!(
        r#"{} ( <span data-type="total-order">{}</span> )"#,
        texts.waiting, wallet.waiting
    );
    let body = format!(
        r#"<div class="imodal-shopping-header"><ul class="tabs">{waiting}{history}{gifts}</ul>{balance}</div>
<div class="imodal-shopping-body"><div class="cart-items"><table class="cart-table">
<thead data-type="orders-head"></thead><tbody data-type="ajax-orders"></tbody></table></div>
<div class="cart-actions"><div class="cart-left-box"><span class="total-items"><span class="balance-bar"><span class="key">{total}:</span><span class="value"><span data-type="total-order">{count}</span> {pieces}</span></span></span></div>
<div class="cart-right-box"><a href="javascript:;" class="btn btn-success disabled" data-type="send-chosen" onclick="shopSendChosen()">{send} (<span data-type="send-count">0</span>)</a></div></div></div>"#,
        waiting = tab("waiting", &waiting),
        history = tab("history", texts.history),
        gifts = tab("gifts", texts.gifts_sent),
        balance = balance_bar(texts, wallet.cash),
        total = texts.waiting_total,
        count = wallet.waiting,
        pieces = texts.pieces,
        send = texts.send_chosen,
    );
    window("orders", texts.my_purchases, &body)
}

pub(super) fn cart_window(texts: &PageTexts, view: &PageView<'_>) -> String {
    let body = format!(
        r#"<div class="imodal-shopping-header"><ul class="tabs"><li><a href="javascript:;">{title}</a></li></ul>{balance}</div>
<div class="imodal-shopping-body"><div class="cart-items"><table class="cart-table">
<thead><tr><th>{all}</th><th>{product}</th><th>{quantity}</th><th>{unit}</th><th>{total}</th><th></th></tr></thead><tbody data-type="ajax-cart"></tbody></table></div>
<div class="cart-actions"><div class="cart-left-box"><span class="total-items"><span class="balance-bar"><span class="key">{cart_total} ( <span data-type="cart-quantity">{in_cart}</span> {pieces} ):</span><span class="value"><span data-type="cart-total-price">0</span> <i class="cash-icon"></i></span></span></span></div>
<div class="cart-right-box"><a href="javascript:;" class="btn btn-default disabled" data-type="cart-delete" onclick="shopCartDelete()">{delete}</a>
<a href="javascript:;" class="btn btn-success disabled" data-type="cart-buy" onclick="shopCartBuy()">{buy}</a></div></div></div>"#,
        title = texts.my_cart,
        balance = balance_bar(texts, view.wallet.cash),
        all = tick_all("cart"),
        product = texts.product,
        quantity = texts.quantity,
        unit = texts.unit_price,
        total = texts.total,
        cart_total = texts.cart_total,
        in_cart = view.in_cart,
        pieces = texts.pieces,
        delete = texts.delete_chosen,
        buy = texts.buy,
    );
    window("cart", texts.my_cart, &body)
}

pub(super) fn gift_window(texts: &PageTexts) -> String {
    let title = format!(r#"{}: <span data-type="gift-product"></span>"#, texts.gift);
    let body = format!(
        r#"<div class="gift-form"><div class="gift-zone">
<label for="gift_name">{name}</label><input class="gift-input" id="gift_name" type="text" maxlength="{MAX_NAME_CHARS}" autocomplete="off">
<label for="gift_message">{message}</label><textarea class="gift-input" id="gift_message" maxlength="{GIFT_MESSAGE_CHARS}"></textarea>
<a href="javascript:;" class="btn btn-success" onclick="shopGiftSend()">{send}</a></div></div>"#,
        name = texts.gift_name,
        message = texts.gift_message,
        send = texts.send,
    );
    window("send-gift", &title, &body)
}

/// The question before something is paid or given away: the script fills in its texts.
pub(super) fn prompt(texts: &PageTexts) -> String {
    format!(
        r#"<div id="shop-prompt" class="btu-prompt-container"><div class="btu-prompt-box"><div class="btu-prompt-header"><h3><span data-type="prompt-title"></span></h3></div>
<div class="btu-prompt-body"><p data-type="prompt-text"></p><div class="btu-actions"><a href="javascript:;" class="btn btn-success" data-type="prompt-yes" onclick="shopPromptYes()"></a>
<a href="javascript:;" class="btn btn-danger" onclick="shopPromptClose()">{}</a></div></div></div></div>"#,
        texts.close
    )
}
