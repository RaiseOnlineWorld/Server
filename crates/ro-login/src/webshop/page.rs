//! The shop's page: our own template with the class names of the official shop's layout (header,
//! wallet, page links, search, product grid, popular products, the windows of the orders and of the
//! cart), the official styles inlined from the local design folder ([`super::assets`]), our own icons
//! ([`super::icons`]) and our own script ([`super::script`]), in Turkish or English
//! ([`super::texts`]). The gift window is ours in the official style, since the pages we could read
//! hold only its empty shell (K212). What the official page has and ours does not:
//! `docs/phase-4/shop-reference.md`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ro_content::{CashShopProduct, CashShopProductId, CashShopTable};
use ro_protocol::enums::{CashShopCategory, CashShopCurrency};

use super::ShopWallet;
use super::answer::ANSWER_SCRIPT;
use super::icons::{icon, sprite};
use super::script::{FALLBACK_STYLES, OWN_STYLES, SCRIPT};
use super::texts::Lang;
use super::windows::{cart_window, gift_window, orders_window, prompt};

/// The products of the "popular" column (the official page's number).
const POPULAR_SHOWN: usize = 10;

/// The path of the page that lists the products the account marked with a heart.
pub(super) const FAVOURITES: &str = "favourites";

/// The pages of the shop: path, title, category (`None`: every product on sale).
pub const PAGES: [(&str, &str, Option<CashShopCategory>); 11] = [
    ("", "Home", None),
    ("popular", "Popular", Some(CashShopCategory::Popular)),
    ("costumes", "Costumes", Some(CashShopCategory::Costumes)),
    ("pets", "Pets", Some(CashShopCategory::Pets)),
    ("mounts", "Mounts", Some(CashShopCategory::Mounts)),
    ("cosmetics", "Cosmetics", Some(CashShopCategory::Cosmetics)),
    ("glory-shop", "Glory", Some(CashShopCategory::GloryShop)),
    ("general", "General", Some(CashShopCategory::General)),
    ("bundles", "Bundles", Some(CashShopCategory::Bundles)),
    ("discounts", "Discounts", Some(CashShopCategory::Discounts)),
    (FAVOURITES, "Favourites", None),
];

/// The icon of a page's link.
fn page_icon(path: &str) -> &'static str {
    match path {
        "popular" => "fire",
        "costumes" => "shirt",
        "pets" => "paw",
        "mounts" => "compass",
        "cosmetics" => "sparkle",
        "glory-shop" => "trophy",
        "general" => "store",
        "bundles" => "gift",
        "discounts" => "percent",
        FAVOURITES => "heart",
        _ => "home",
    }
}

/// The page of `path`, if the shop has one.
pub fn page_of(path: &str) -> Option<(&'static str, Option<CashShopCategory>)> {
    PAGES
        .iter()
        .find(|(p, _, _)| *p == path)
        .map(|(_, title, category)| (*title, *category))
}

/// `text` with the five HTML special characters escaped.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// The icon class of a currency (the official shop's names).
pub fn currency_icon(currency: CashShopCurrency) -> &'static str {
    match currency {
        CashShopCurrency::RiseCash => "cash-icon",
        CashShopCurrency::ActionPoint => "acp-icon",
        CashShopCurrency::Coin => "goldbar-icon",
    }
}

/// The cart button of `product`: like the official pages, only for a product for Rise Cash (K212).
fn cart_button(product: &CashShopProduct, class: &str, inner: &str) -> String {
    if product.currency != CashShopCurrency::RiseCash {
        return String::new();
    }
    format!(
        r#"<a href="javascript:;" class="{class}" data-id="{id}" onclick="shopCartAdd(this)"><span class="{inner}">{icon}</span></a>"#,
        id = product.id.0,
        icon = icon("cart"),
    )
}

/// The heart of `product`, full for a favourite.
fn heart(product: &CashShopProduct, class: &str, view: &PageView<'_>) -> String {
    let active = if view.favourites.contains(&product.id) {
        " active"
    } else {
        ""
    };
    format!(
        r#"<a href="javascript:;" class="{class}{active}" data-favourite="{id}" title="{title}" onclick="shopFavourite(this)">{icon}</a>"#,
        id = product.id.0,
        title = view.lang.page().favourite,
        icon = icon("heart"),
    )
}

/// The price of `product`, which buys it.
fn price_button(product: &CashShopProduct, class: &str, value: &str) -> String {
    let old = product
        .old_price
        .map(|old| format!("<s>{old}</s>"))
        .unwrap_or_default();
    format!(
        r#"<a href="javascript:;" class="{class}" data-id="{id}" data-name="{name}" data-price="{price}" onclick="shopBuy(this)"><span class="{value}">{old}{price}</span><i class="{icon}"></i></a>"#,
        id = product.id.0,
        name = escape(&product.name),
        price = product.price,
        icon = currency_icon(product.currency),
    )
}

fn product_card(out: &mut String, product: &CashShopProduct, view: &PageView<'_>) {
    let texts = view.lang.page();
    let heart = heart(product, "favorite-icon favorite-btn", view);
    let id = product.id.0;
    let image = product.first_image().map(escape).unwrap_or_default();
    let name = escape(&product.name);
    let details = escape(&product.description).replace('\n', "<br>");
    let mut actions = cart_button(product, "cart", "add-cart-icon");
    // Ours: on the official page one buys first and gives the waiting order away, which works here too.
    if product.currency == CashShopCurrency::RiseCash && product.is_giftable {
        let _ = write!(
            actions,
            r#"<a href="javascript:;" class="cart gift" data-id="{id}" data-name="{name}" data-price="{price}" title="{give}" onclick="shopGiftOpen(this)"><span class="add-cart-icon">{icon}</span></a>"#,
            price = product.price,
            give = texts.gift,
            icon = icon("gift"),
        );
    }
    actions.push_str(&price_button(product, "value-box", "value"));
    let _ = write!(
        out,
        r#"<li class="product-item product-{id}">{heart}<a class="tipsy" title="{details}"><span class="img-wrapper"><img src="/images/{image}" loading="lazy" alt=""></span></a><span class="product-info"><span class="product-name">{name}</span><span class="product-actions">{actions}</span></span></li>"#,
    );
}

/// A line of the "popular" column.
fn popular_item(out: &mut String, product: &CashShopProduct, view: &PageView<'_>) {
    let _ = write!(
        out,
        r#"<div class="rn-popular-item"><div class="rn-popular-img"><img src="/images/{image}" loading="lazy" alt=""></div><div class="rn-popular-info"><span class="rn-popular-name">{name}</span><div class="rn-popular-actions">{heart}{cart}</div></div>{price}</div>"#,
        image = product.first_image().map(escape).unwrap_or_default(),
        name = escape(&product.name),
        heart = heart(product, "rn-fav-btn", view),
        cart = cart_button(product, "rn-cart-btn", "ico"),
        price = price_button(product, "rn-popular-price", "rn-current-price"),
    );
}

/// The products a page lists: those on sale, in the page's order.
pub fn listed(table: &CashShopTable, category: Option<CashShopCategory>) -> Vec<&CashShopProduct> {
    let all = match category {
        Some(category) => table.of_category(category),
        None => table.in_list_order(),
    };
    all.into_iter().filter(|p| p.is_on_sale).collect()
}

/// What a page shows.
#[derive(Debug, Clone, Copy)]
pub(super) struct PageView<'a> {
    /// Its language.
    pub lang: Lang,
    /// The official styles.
    pub styles: &'a str,
    /// Its path in [`PAGES`].
    pub path: &'a str,
    /// The products it lists.
    pub products: &'a [&'a CashShopProduct],
    /// The products of the category "popular", of which the column shows the first.
    pub popular: &'a [&'a CashShopProduct],
    /// The products the account marked with a heart.
    pub favourites: &'a BTreeSet<CashShopProductId>,
    /// The page token.
    pub token: &'a str,
    /// The account's side of the header.
    pub wallet: ShopWallet,
    /// The pieces in the cart.
    pub in_cart: u16,
}

/// The page links, the orders and cart buttons, the wallet and the language switch.
fn header(view: &PageView<'_>) -> String {
    let texts = view.lang.page();
    let (token, code) = (view.token, view.lang.code());
    let mut nav = String::new();
    for (page, title, _) in PAGES {
        let active = if page == view.path { " active" } else { "" };
        let _ = write!(
            nav,
            r#"<a href="/{page}?token={token}&amp;lang={code}" class="nav-link{active}">{icon}<span>{title}</span></a>"#,
            icon = icon(page_icon(page)),
        );
    }
    let waiting = view.wallet.waiting;
    let hidden = if waiting > 0 {
        ""
    } else {
        r#" style="display:none""#
    };
    format!(
        r#"<header class="site-header"><div class="header-inner">
<a href="/?token={token}&amp;lang={code}" class="header-logo"><img src="/assets/img/logo.png" alt="Rise Online World"></a>
<nav class="header-nav" lang="en">{nav}</nav>
<div class="header-right">
<a href="javascript:;" class="action-btn" onclick="shopOrders('waiting')">{inbox}<span class="action-label">{orders}</span><span class="badge badge-gold" data-type="total-order"{hidden}>{waiting}</span></a>
<a href="javascript:;" class="action-btn" onclick="shopCart()">{bag}<span class="action-label">{cart}</span><span class="badge badge-gold" data-type="cart-quantity">{in_cart}</span></a>
<div class="header-sep"></div>
<div class="wallet-capsule"><div class="wallet-details"><div class="wallet-balance">
<img src="/imgs/rise-cash-icon.png" alt="RC" class="coin-icon"><span class="amount" data-type="balance">{cash}</span>
</div><div class="wallet-premium">{crown}<span>Premium: <span data-type="premium">{premium}</span> {days}</span></div></div></div>
<div class="header-sep"></div>
<a href="/{path}?token={token}&amp;lang={other}" class="language-link" title="{change}">{language}{shown}</a>
</div></div></header>"#,
        inbox = icon("inbox"),
        bag = icon("bag"),
        crown = icon("crown"),
        language = icon("language"),
        orders = texts.orders,
        cart = texts.cart,
        in_cart = view.in_cart,
        cash = view.wallet.cash,
        premium = view.wallet.premium_days,
        days = texts.days,
        path = view.path,
        other = view.lang.other().code(),
        change = texts.change_language,
        shown = code.to_uppercase(),
    )
}

/// The whole page of `view`.
pub(super) fn render(view: &PageView<'_>) -> String {
    let texts = view.lang.page();
    let mut grid = String::with_capacity(view.products.len().saturating_mul(1024));
    for product in view.products {
        product_card(&mut grid, product, view);
    }
    if view.products.is_empty() {
        let _ = write!(
            grid,
            r#"<li class="no-products">{}</li>"#,
            texts.no_products
        );
    }
    let mut popular = String::new();
    for product in view.popular.iter().take(POPULAR_SHOWN) {
        popular_item(&mut popular, product, view);
    }
    format!(
        r#"<!DOCTYPE html>
<html lang="{lang}"><head><meta charset="utf-8"><meta name="token" content="{token}">
<title>{title} - Rise Online World</title>
<style>{styles}</style>
<style>{OWN_STYLES}</style>
</head><body>
{sprite}
{header}
<main class="page-content"><div class="rn-layout"><div class="rn-products-area">
<div class="search-box product-search-form"><div class="search-input-wrapper"><div class="search-input-box"><span class="search-icon-btn">{search_icon}</span><input type="text" class="search-input" placeholder="{search}" autocomplete="off" oninput="shopSearch(this.value)"></div></div></div>
<div class="rn-products-grid"><div class="category-products-list"><ul class="scrollstyle category-products">{grid}</ul></div></div>
</div><aside class="rn-sidebar"><div class="rn-sidebar-box"><div class="rn-sidebar-title">{fire}<h3>{popular_title}</h3></div><div class="rn-sidebar-list">{popular}</div></div></aside></div></main>
{orders}
{cart}
{gift}
{prompt}
<div id="shop-message" class="shop-message"></div>
<script>var T={script_texts};{SCRIPT}</script>
<script>{ANSWER_SCRIPT}</script>
</body></html>"#,
        lang = view.lang.code(),
        token = view.token,
        title = texts.title,
        styles = if view.styles.is_empty() {
            FALLBACK_STYLES
        } else {
            view.styles
        },
        sprite = sprite(),
        header = header(view),
        search_icon = icon("search"),
        search = texts.search,
        fire = icon("fire"),
        popular_title = texts.popular,
        orders = orders_window(texts, view.wallet),
        cart = cart_window(texts, view),
        gift = gift_window(texts),
        prompt = prompt(texts),
        script_texts = view.lang.script(),
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in super::super) fn product() -> CashShopProduct {
        CashShopProduct {
            id: ro_content::CashShopProductId(1),
            name: String::new(),
            description: String::new(),
            price: 1,
            currency: CashShopCurrency::RiseCash,
            old_price: None,
            stock: None,
            limits: ro_content::CashShopLimits::default(),
            is_on_sale: true,
            is_giftable: true,
            sort_order: 0,
            categories: Vec::new(),
            images: vec!["a.png".to_owned()],
            items: Vec::new(),
            premiums: Vec::new(),
        }
    }

    pub(in super::super) fn view<'a>(
        products: &'a [&'a CashShopProduct],
        lang: Lang,
    ) -> PageView<'a> {
        PageView {
            lang,
            styles: "/*official*/",
            path: "pets",
            products,
            popular: products,
            favourites: const { &BTreeSet::new() },
            token: "tok",
            wallet: ShopWallet {
                cash: 42,
                waiting: 2,
                premium_days: 30,
            },
            in_cart: 3,
        }
    }

    #[test]
    fn product_text_is_escaped_and_every_page_is_linked() {
        assert_eq!(
            escape(r#"<a href="x">'&'</a>"#),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;"
        );
        let html = render(&view(&[], Lang::English));
        assert!(html.contains("/*official*/"));
        assert!(html.contains(r#"<meta name="token" content="tok">"#));
        assert!(html.contains(r#">42</span>"#));
        assert!(html.contains(r#"<span data-type="cart-quantity">3</span>"#));
        assert_eq!(html.matches("class=\"nav-link").count(), PAGES.len());
        assert!(html.contains("nav-link active\">"));
        assert!(html.contains("There is no product to show here."));
        assert_eq!(page_of("pets").map(|p| p.0), Some("Pets"));
        assert!(page_of("../x").is_none());
        // C-1: the browser asks for a product's picture when it comes into view.
        let product = product();
        let html = render(&view(&[&product], Lang::English));
        assert!(html.contains(r#"<img src="/images/a.png" loading="lazy""#));
        assert!(!html.contains("There is no product to show here."));
    }

    #[test]
    fn the_header_shows_what_waits_and_the_premium_days() {
        let mut view = view(&[], Lang::Turkish);
        let html = render(&view);
        let badge = r#"<span class="badge badge-gold" data-type="total-order""#;
        assert!(html.contains(&format!("{badge}>2</span>")));
        assert!(html.contains(r#"Premium: <span data-type="premium">30</span> Gün"#));
        view.wallet.waiting = 0;
        let html = render(&view);
        assert!(html.contains(&format!(r#"{badge} style="display:none">0</span>"#)));
    }

    #[test]
    fn the_page_is_in_its_language_and_leads_to_the_other_one() {
        let turkish = render(&view(&[], Lang::Turkish));
        let english = render(&view(&[], Lang::English));
        for (html, lang, own, other) in [
            (&turkish, "tr", "Satın Alımlarım", "My purchases"),
            (&english, "en", "My purchases", "Satın Alımlarım"),
        ] {
            assert!(html.contains(&format!(r#"<html lang="{lang}">"#)));
            assert!(html.contains(own) && !html.contains(other), "{lang}");
            // The page links keep the language, the switch changes it.
            let kept = format!(r#"href="/mounts?token=tok&amp;lang={lang}""#);
            assert!(html.contains(&kept), "{lang}");
        }
        let switch = r#"href="/pets?token=tok&amp;lang=en" class="language-link""#;
        assert!(turkish.contains(switch));
        assert!(english.contains(&switch.replace("lang=en", "lang=tr")));
    }

    #[test]
    fn a_favourite_has_a_full_heart_on_its_card_and_in_the_column() {
        let (marked, mut other) = (product(), product());
        other.id = CashShopProductId(2);
        let favourites = BTreeSet::from([marked.id]);
        let products = [&marked, &other];
        let mut view = view(&products, Lang::Turkish);
        view.favourites = &favourites;
        let html = render(&view);
        for class in ["favorite-icon favorite-btn", "rn-fav-btn"] {
            let full = format!(r#"class="{class} active" data-favourite="1""#);
            let empty = format!(r#"class="{class}" data-favourite="2""#);
            assert!(html.contains(&full) && html.contains(&empty), "{class}");
        }
    }

    #[test]
    fn the_popular_column_shows_ten_and_escapes_them() {
        let mut product = product();
        product.name = "<b>x</b>".to_owned();
        let many = vec![&product; POPULAR_SHOWN + 1];
        let html = render(&view(&many, Lang::English));
        assert_eq!(
            html.matches(r#"class="rn-popular-item""#).count(),
            POPULAR_SHOWN
        );
        assert!(!html.contains("<b>x</b>"));
    }

    /// Nothing of the page comes from another host, and every icon it names is in its sprite.
    #[test]
    fn the_page_names_no_other_host_and_only_its_own_icons() {
        let product = product();
        let html = render(&view(&[&product], Lang::English));
        assert!(!html.contains("http://") && !html.contains("https://") && !html.contains("=\"//"));
        let mut named = 0;
        for part in html.split("#i-").skip(1) {
            let name = part.split('"').next().unwrap_or_default();
            if name.contains('\'') {
                continue; // The script's own helper, checked in `script`.
            }
            assert!(crate::webshop::icons::has(name), "{name}");
            named += 1;
        }
        assert!(named > PAGES.len(), "vacuum guard: {named}");
    }
}
