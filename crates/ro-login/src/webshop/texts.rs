//! The page's texts in Turkish and English (our own wording after the official shop's windows,
//! `guessed`). The page asks for its language in the `lang` query and the `lang` header; without one
//! it is Turkish, as the official shop's pages are. The names of the pages stay English in both, like
//! there.

use axum::http::HeaderMap;
use serde_json::{Map, Value};

/// A language of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    /// Turkish.
    #[default]
    Turkish,
    /// English.
    English,
}

impl Lang {
    /// The language a request names; Turkish for none and for one the page does not have.
    pub fn of(code: Option<&str>) -> Self {
        match code {
            Some("en") => Self::English,
            _ => Self::Turkish,
        }
    }

    /// The language of a call: its `lang` header.
    pub(crate) fn of_call(headers: &HeaderMap) -> Self {
        Self::of(headers.get("lang").and_then(|v| v.to_str().ok()))
    }

    /// Its code in a query, a header and the page's `lang` attribute.
    pub fn code(self) -> &'static str {
        match self {
            Self::Turkish => "tr",
            Self::English => "en",
        }
    }

    /// The language the page's switch leads to.
    pub(super) fn other(self) -> Self {
        match self {
            Self::Turkish => Self::English,
            Self::English => Self::Turkish,
        }
    }

    /// An answer's text, which the code names in English, in this language; one without a Turkish form
    /// stays English.
    pub fn say(self, text: &'static str) -> &'static str {
        match self {
            Self::English => text,
            Self::Turkish => ANSWERS
                .iter()
                .find(|(english, _)| *english == text)
                .map_or(text, |(_, turkish)| turkish),
        }
    }

    pub(super) fn page(self) -> &'static PageTexts {
        match self {
            Self::Turkish => &TURKISH,
            Self::English => &ENGLISH,
        }
    }

    /// The texts of the page's script as a JSON object.
    pub(super) fn script(self) -> String {
        let texts: Map<String, Value> = SCRIPT_TEXTS
            .iter()
            .map(|(key, turkish, english)| {
                let text = match self {
                    Self::Turkish => *turkish,
                    Self::English => *english,
                };
                ((*key).to_owned(), Value::from(text))
            })
            .collect();
        Value::Object(texts).to_string()
    }
}

/// The texts of the page's own markup.
#[derive(Debug)]
pub(super) struct PageTexts {
    pub title: &'static str,
    pub orders: &'static str,
    pub cart: &'static str,
    pub days: &'static str,
    pub change_language: &'static str,
    pub search: &'static str,
    pub popular: &'static str,
    pub favourite: &'static str,
    pub no_products: &'static str,
    /// The links below the cards: the first page, the one before, the one after, the last.
    pub first: &'static str,
    pub previous: &'static str,
    pub next: &'static str,
    pub last: &'static str,
    pub pieces: &'static str,
    pub my_purchases: &'static str,
    pub waiting: &'static str,
    pub history: &'static str,
    pub gifts_sent: &'static str,
    pub balance: &'static str,
    pub waiting_total: &'static str,
    pub send_chosen: &'static str,
    pub my_cart: &'static str,
    pub product: &'static str,
    pub quantity: &'static str,
    pub unit_price: &'static str,
    pub total: &'static str,
    pub cart_total: &'static str,
    pub delete_chosen: &'static str,
    pub buy: &'static str,
    pub gift: &'static str,
    pub gift_name: &'static str,
    pub gift_message: &'static str,
    pub send: &'static str,
    pub close: &'static str,
}

const TURKISH: PageTexts = PageTexts {
    title: "Mağaza",
    orders: "Sipariş",
    cart: "Sepet",
    days: "Gün",
    change_language: "Dil Değiştir",
    search: "Arama..",
    popular: "Popüler Ürünler",
    favourite: "Favori",
    no_products: "Bu alanda gösterilecek bir ürün bulunmuyor.",
    // The official page's own words.
    first: "İlk",
    previous: "Önceki",
    next: "Sonraki",
    last: "Son",
    pieces: "adet",
    my_purchases: "Satın Alımlarım",
    waiting: "Bekleyenler",
    history: "İşlem Geçmişi",
    gifts_sent: "Hediye Gönderimlerim",
    balance: "Bakiye",
    waiting_total: "Toplam bekleyen",
    send_chosen: "Seçilenleri Oyuna Gönder",
    my_cart: "Alışveriş Sepetim",
    product: "Ürün",
    quantity: "Adet",
    unit_price: "Birim",
    total: "Toplam",
    cart_total: "Sepetin toplam tutarı",
    delete_chosen: "Seçili Olanları Sil",
    buy: "Satın Al",
    gift: "Hediye Et",
    gift_name: "Karakter adı",
    gift_message: "Not (isteğe bağlı)",
    send: "Gönder",
    close: "Kapat",
};

const ENGLISH: PageTexts = PageTexts {
    title: "Shop",
    orders: "Orders",
    cart: "Cart",
    days: "days",
    change_language: "Change language",
    search: "Search..",
    popular: "Popular products",
    favourite: "Favourite",
    no_products: "There is no product to show here.",
    first: "First",
    previous: "Previous",
    next: "Next",
    last: "Last",
    pieces: "pieces",
    my_purchases: "My purchases",
    waiting: "Waiting",
    history: "History",
    gifts_sent: "Gifts I sent",
    balance: "Balance",
    waiting_total: "Waiting in all",
    send_chosen: "Send chosen to the game",
    my_cart: "My cart",
    product: "Product",
    quantity: "Quantity",
    unit_price: "Price",
    total: "Total",
    cart_total: "Total of the cart",
    delete_chosen: "Remove chosen",
    buy: "Buy",
    gift: "Give as a gift",
    gift_name: "Character name",
    gift_message: "Note (optional)",
    send: "Send",
    close: "Close",
};

/// The texts of the script: key, Turkish, English. `{0}`, `{1}` are filled in by the script, which
/// writes them as text, never as markup.
const SCRIPT_TEXTS: [(&str, &str, &str); 40] = [
    ("product", "Ürün", "Product"),
    ("price", "Fiyat", "Price"),
    ("withdrawn", "Çekilme Tarihi", "Sent to the game"),
    ("gift", "Hediye Et", "Gift"),
    ("date", "Tarih", "Date"),
    ("title", "Başlık", "Title"),
    ("recipient", "Alıcı", "Recipient"),
    ("note", "Not", "Note"),
    ("gift_from", "Hediye eden:", "Gift from"),
    ("refuse", "Reddet", "Refuse"),
    (
        "refuse_question",
        "Bu hediye reddedilsin mi? Rise Cash gönderene geri gider. Bu geri alınamaz.",
        "Refuse this gift? The Rise Cash goes back to the giver. This cannot be undone.",
    ),
    (
        "refused",
        "Reddedildi, Rise Cash geri verildi",
        "Refused, Rise Cash returned",
    ),
    ("no_orders", "Henüz Sipariş Yok", "No orders yet"),
    (
        "no_orders_text",
        "Bu alanda gösterilecek bir sipariş veya ürün bulunmuyor.",
        "There is no order or product to show here.",
    ),
    ("no_cart", "Sepetiniz Boş", "Your cart is empty"),
    (
        "no_cart_text",
        "Sepetinize henüz bir ürün eklemediniz.",
        "You have not put a product into your cart yet.",
    ),
    ("buy", "Satın Al", "Buy"),
    (
        "buy_question",
        "{0} ürününü {1} karşılığında satın almak istiyor musunuz?",
        "Buy {0} for {1}?",
    ),
    (
        "cart_question",
        "Seçilen ürünleri {0} Rise Cash karşılığında satın almak istiyor musunuz?",
        "Buy the chosen products for {0} Rise Cash?",
    ),
    ("give", "Hediye Et", "Give as a gift"),
    (
        "gift_question",
        "Bu hediyeyi {0} adlı karaktere göndermek istiyor musunuz? Geri alınamaz.",
        "Send this gift to {0}? It cannot be taken back.",
    ),
    (
        "gift_no_name",
        "Karakter adını yazın.",
        "Write the name of a character.",
    ),
    (
        "unconfirmed",
        "Satın alma onaylanamadı. Tekrar almadan önce siparişlerinize bakın.",
        "Your purchase was not confirmed. Look in your orders box before you buy again.",
    ),
    (
        "gift_unconfirmed",
        "Hediye onaylanamadı. Tekrar denemeden önce siparişlerinize bakın.",
        "Your gift was not confirmed. Look in your orders box before you try again.",
    ),
    (
        "no_answer",
        "Mağaza yanıt vermedi. Tekrar deneyin.",
        "The shop did not answer. Try again.",
    ),
    (
        "open_in_game",
        "Siparişi göndermek için mağazayı oyun içinden açın.",
        "Open the shop in the game to send an order.",
    ),
    (
        "sending",
        "{0}/{1} oyuna gönderiliyor, lütfen bu sayfayı kapatmayın.",
        "Sending {0}/{1} to the game, please keep this page open.",
    ),
    (
        "sent",
        "{0} sipariş oyuna gönderildi.",
        "{0} orders were sent to the game.",
    ),
    (
        "send_stopped",
        "{0} sipariş gönderildi, {1} sipariş bekliyor. \"{2}\" gönderilemedi: {3}",
        "{0} orders were sent, {1} still wait. \"{2}\" could not be sent: {3}",
    ),
    (
        "send_reason",
        "nedeni oyundaki sohbet penceresinde olabilir.",
        "the game's chat window may say why.",
    ),
    (
        "answer_not_in_game",
        "karakteriniz oyunda, canlı ve boşta olmalı.",
        "your character must be in the game, alive and not busy.",
    ),
    (
        "answer_no_room",
        "envanteriniz dolu.",
        "your inventory is full.",
    ),
    (
        "answer_too_heavy",
        "envanteriniz çok ağır.",
        "your inventory is too heavy.",
    ),
    (
        "answer_other",
        "oyun siparişi kabul etmedi.",
        "the game did not take the order.",
    ),
    (
        "send_unknown",
        "{0} sipariş gönderildi, gönderim durdu. Siparişlerinize tekrar bakın.",
        "{0} orders were sent, then the sending stopped. Look at your orders again.",
    ),
    ("remove", "Sil", "Remove"),
    ("less", "Azalt", "Less"),
    ("send_failed", "Gönderilemedi", "Not sent"),
    (
        "gift_premium",
        "Premium'un bekleyen hediyeleri de onunla gider.",
        "The premium's waiting free pieces go with it.",
    ),
    ("more", "Artır", "More"),
];

/// The answers of the shop: English (as the code names them), Turkish.
const ANSWERS: [(&str, &str); 45] = [
    (
        "Open the shop from the game while your character is in the game.",
        "Mağazayı karakteriniz oyundayken oyun içinden açın.",
    ),
    (
        "Your character is not in the game right now. Try again in a moment.",
        "Karakteriniz şu anda oyunda değil. Biraz sonra tekrar deneyin.",
    ),
    (
        "Too many requests at once. Try again in a moment.",
        "Aynı anda çok fazla istek geldi. Biraz sonra tekrar deneyin.",
    ),
    (
        "Your purchase was not confirmed. Look in your orders box before you buy again.",
        "Satın alma onaylanamadı. Tekrar almadan önce siparişlerinize bakın.",
    ),
    (
        "Your gift was not confirmed. Look in your orders box before you try again.",
        "Hediye onaylanamadı. Tekrar denemeden önce siparişlerinize bakın.",
    ),
    (
        "The shop is unavailable. Try again later.",
        "Mağaza şu anda kullanılamıyor. Daha sonra tekrar deneyin.",
    ),
    (
        "The shop is busy. Nothing was bought. Try again in a moment.",
        "Mağaza meşgul. Hiçbir şey satın alınmadı. Biraz sonra tekrar deneyin.",
    ),
    ("no such product", "Böyle bir ürün yok."),
    (
        "Bought. Your order waits in your orders box.",
        "Satın alındı. Siparişiniz bekleyenlerde.",
    ),
    (
        "Bought. Your orders wait in your orders box.",
        "Satın alındı. Siparişleriniz bekleyenlerde.",
    ),
    (
        "Your gift was sent. It waits in the recipient's orders box.",
        "Hediyeniz gönderildi. Alıcının bekleyen siparişlerinde.",
    ),
    ("Write the name of a character.", "Karakter adını yazın."),
    (
        "Your message is longer than 200 characters.",
        "Notunuz 200 karakterden uzun.",
    ),
    (
        "You can put 1 to 20 of a product into the cart.",
        "Bir üründen sepete 1 ile 20 adet koyabilirsiniz.",
    ),
    (
        "Your cart is full (50 pieces).",
        "Sepetiniz dolu (50 adet).",
    ),
    (
        "Your cart changed. Look at it again.",
        "Sepetiniz değişti. Tekrar bakın.",
    ),
    ("Added to your cart.", "Sepetinize eklendi."),
    (
        "Only products for Rise Cash go into the cart.",
        "Sepete yalnızca Rise Cash ile satılan ürünler eklenir.",
    ),
    (
        "Choose what you want to buy.",
        "Satın almak istediklerinizi seçin.",
    ),
    (
        "The total changed. Look at your cart again.",
        "Toplam tutar değişti. Sepetinize tekrar bakın.",
    ),
    ("Nothing was bought.", "Hiçbir şey satın alınmadı."),
    ("This product is not on sale.", "Bu ürün satışta değil."),
    ("This product is sold out.", "Bu ürün tükendi."),
    (
        "This character has this mount or pet already.",
        "Bu karakterde bu binek veya evcil hayvan zaten var.",
    ),
    (
        "This product cannot be delivered yet.",
        "Bu ürün henüz teslim edilemiyor.",
    ),
    (
        "This product is for another nation.",
        "Bu ürün diğer ırk için.",
    ),
    (
        "This product is for another class.",
        "Bu ürün başka bir sınıf için.",
    ),
    (
        "This product is for the other gender.",
        "Bu ürün diğer cinsiyet için.",
    ),
    (
        "Your level is too low for this product.",
        "Seviyeniz bu ürün için yetersiz.",
    ),
    (
        "You do not have enough Rise Cash.",
        "Yeterli Rise Cash bakiyeniz yok.",
    ),
    (
        "You do not have enough Action Points.",
        "Yeterli Aksiyon Puanınız yok.",
    ),
    ("You do not have enough gold.", "Yeterli altınınız yok."),
    (
        "This product cannot be given as a gift.",
        "Bu ürün hediye edilemez.",
    ),
    (
        "Only products for Rise Cash can be bought together.",
        "Yalnızca Rise Cash ile satılan ürünler birlikte alınabilir.",
    ),
    (
        "Your character cannot buy now. Try again in a moment.",
        "Karakteriniz şu anda satın alamıyor. Biraz sonra tekrar deneyin.",
    ),
    ("The purchase was refused.", "Satın alma reddedildi."),
    (
        "This purchase is still running. Look in your orders box in a moment.",
        "Bu satın alma hâlâ sürüyor. Biraz sonra siparişlerinize bakın.",
    ),
    (
        "This character cannot receive a gift.",
        "Bu karaktere hediye gönderilemez.",
    ),
    (
        "Too many gifts at once. Try again in a minute.",
        "Çok fazla hediye denemesi yaptınız. Bir dakika sonra tekrar deneyin.",
    ),
    (
        "This is a character of your own account. Buy the product instead.",
        "Bu karakter kendi hesabınızda. Ürünü doğrudan satın alın.",
    ),
    (
        "This is a character of your own account. It can take the order out of the orders box itself.",
        "Bu karakter kendi hesabınızda. Siparişi bekleyenlerden kendisi alabilir.",
    ),
    (
        "A free piece of a premium cannot be given alone. Give the premium.",
        "Premium hediyesi tek başına hediye edilemez. Premium'u hediye edin.",
    ),
    (
        "A piece of this premium was sent into the game already, so it cannot be given away.",
        "Bu premium'un bir hediyesi oyuna gönderildi, artık hediye edilemez.",
    ),
    (
        "This order does not wait in your orders box any more.",
        "Bu sipariş artık bekleyenlerinizde değil.",
    ),
    (
        "You may not trade while you are punished.",
        "Cezalıyken ticaret yapamazsınız.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_names_its_language_and_turkish_is_the_first() {
        for (code, lang) in [
            (None, Lang::Turkish),
            (Some("tr"), Lang::Turkish),
            (Some("en"), Lang::English),
            (Some("<script>"), Lang::Turkish),
        ] {
            assert_eq!(Lang::of(code), lang, "{code:?}");
        }
        assert_eq!(Lang::of(Some(Lang::Turkish.other().code())), Lang::English);
        assert_eq!(Lang::of(Some(Lang::English.other().code())), Lang::Turkish);
    }

    #[test]
    fn each_answer_stands_once_and_an_unknown_one_stays_as_it_is() {
        for (english, turkish) in ANSWERS {
            assert_eq!(
                ANSWERS.iter().filter(|(e, _)| *e == english).count(),
                1,
                "{english}"
            );
            assert_eq!(Lang::Turkish.say(english), turkish);
            assert_eq!(Lang::English.say(english), english);
        }
        assert_eq!(
            Lang::Turkish.say("not a text of ours"),
            "not a text of ours"
        );
    }

    /// The script's texts go into a `<script>` element: nothing in them may end it.
    #[test]
    fn the_scripts_texts_are_an_object_that_cannot_leave_its_element() {
        for lang in [Lang::Turkish, Lang::English] {
            let texts = lang.script();
            assert!(!texts.contains('<'), "{texts}");
            let read: Value = serde_json::from_str(&texts).unwrap();
            assert_eq!(read.as_object().unwrap().len(), SCRIPT_TEXTS.len());
        }
    }
}
