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

/// The longest name the "popular" column shows whole; a longer one is cut to it and "..". Verified from
/// the official column (user, 2026-12-24): "Complete Premium(Farm/XP/Battle)" shows as its first 26
/// characters and ".."; the cart and buy links keep the full name.
const POPULAR_NAME_CHARS: usize = 26;

/// The product cards one page shows (every listing page of the official shop).
const PER_PAGE: usize = 12;

/// The page links on each side of the open page (the official pagination: current - 3 to current + 3).
const PAGE_LINKS_AROUND: usize = 3;

/// The path of the page that lists the products the account marked with a heart.
pub(super) const FAVOURITES: &str = "favourites";

/// The longest search text a page takes (`guessed`; product names are shorter); the rest is dropped.
pub(super) const MAX_QUERY_CHARS: usize = 64;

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
        r#"<a href="javascript:;" data-type="favorite" data-id="{id}" class="{class}{active}" title="{title}" onclick="shopFavourite(this)">{icon}</a>"#,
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

/// `name` as the "popular" column shows it: cut after [`POPULAR_NAME_CHARS`] characters.
fn popular_name(name: &str) -> String {
    if name.chars().count() <= POPULAR_NAME_CHARS {
        return name.to_owned();
    }
    let mut cut: String = name.chars().take(POPULAR_NAME_CHARS).collect();
    cut.push_str("..");
    cut
}

/// A line of the "popular" column, in the official column's shape: picture; name, heart and cart button;
/// the price link that buys, with the old price struck out (empty without one) and the currency.
fn popular_item(out: &mut String, product: &CashShopProduct, view: &PageView<'_>) {
    let id = product.id.0;
    let name = escape(&product.name);
    let price = product.price;
    let data = format!(r#"data-id="{id}" data-name="{name}" data-price="{price}""#);
    // Like the official pages, the cart takes only products for Rise Cash (K212).
    let cart = if product.currency == CashShopCurrency::RiseCash {
        format!(
            r#"<a href="javascript:;" {data} onclick="shopCartAdd(this)" class="rn-cart-btn">{icon}</a>"#,
            icon = icon("cart"),
        )
    } else {
        String::new()
    };
    let _ = write!(
        out,
        r#"<div class="rn-popular-item"><div class="rn-popular-img"><img src="/images/{image}" loading="lazy" alt=""></div><div class="rn-popular-info"><span class="rn-popular-name">{shown}</span><div class="rn-popular-actions">{heart}{cart}</div></div><a href="javascript:;" {data} onclick="shopBuy(this)" class="rn-popular-price"><s class="rn-old-price">{old}</s><span class="rn-current-price">{price}</span><i class="{currency} rn-currency-icon"></i></a></div>"#,
        image = product.first_image().map(escape).unwrap_or_default(),
        shown = escape(&popular_name(&product.name)),
        heart = heart(product, "rn-fav-btn", view),
        old = product
            .old_price
            .map(|old| old.to_string())
            .unwrap_or_default(),
        currency = currency_icon(product.currency),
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

/// The products of `products` whose name holds `query`, case aside; all of them for an empty query.
fn searched<'a>(products: &[&'a CashShopProduct], query: &str) -> Vec<&'a CashShopProduct> {
    let wanted = query.trim().to_lowercase();
    products
        .iter()
        .copied()
        .filter(|p| wanted.is_empty() || p.name.to_lowercase().contains(&wanted))
        .collect()
}

/// The pages `count` products fill, at least one.
fn page_count(count: usize) -> usize {
    count.div_ceil(PER_PAGE).max(1)
}

/// `text` for a query string: every byte but the unreserved ones (RFC 3986) percent-encoded.
fn url_encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// The links below the cards, as on the official pages: First, Previous, the pages from the open one - 3
/// to + 3, Next, Last; `data-page` names the page a link leads to, the open page is `active`, a link
/// that leads nowhere `disabled`. First, and Previous on the first page, lead to the list without a
/// page number; every other link names its page. A list of one page has none.
fn pagination(view: &PageView<'_>, current: usize, last: usize) -> String {
    if last <= 1 {
        return String::new();
    }
    let texts = view.lang.page();
    let search = if view.query.is_empty() {
        String::new()
    } else {
        format!("&amp;q={}", url_encoded(view.query))
    };
    let link = |out: &mut String, page: usize, label: &str, class: &str, numbered: bool| {
        let class = if class.is_empty() {
            String::new()
        } else {
            format!(r#" class="{class}""#)
        };
        let number = if numbered {
            format!("&amp;page={page}")
        } else {
            String::new()
        };
        let _ = write!(
            out,
            r#"<li><a data-page="{page}" href="/{path}?token={token}&amp;lang={code}{number}{search}"{class}>{label}</a></li>"#,
            path = view.path,
            token = view.token,
            code = view.lang.code(),
        );
    };
    let (at_first, at_last) = (current <= 1, current >= last);
    let state = |off: bool| if off { "disabled" } else { "" };
    let previous = current.saturating_sub(1).max(1);
    let next = current.saturating_add(1).min(last);
    let mut out = String::from(r#"<ul class="pagination">"#);
    link(&mut out, 1, texts.first, state(at_first), false);
    link(
        &mut out,
        previous,
        texts.previous,
        state(at_first),
        !at_first,
    );
    let from = current.saturating_sub(PAGE_LINKS_AROUND).max(1);
    let to = current.saturating_add(PAGE_LINKS_AROUND).min(last);
    for page in from..=to {
        let active = if page == current { "active" } else { "" };
        link(&mut out, page, &page.to_string(), active, true);
    }
    link(&mut out, next, texts.next, state(at_last), true);
    link(&mut out, last, texts.last, state(at_last), true);
    out.push_str("</ul>");
    out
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
    /// The products it lists, of which it shows the page [`Self::page`] that hold [`Self::query`].
    pub products: &'a [&'a CashShopProduct],
    /// The page of the list asked for, from 1; a number beyond the last shows the last.
    pub page: usize,
    /// The search text, empty for none.
    pub query: &'a str,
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
    let found = searched(view.products, view.query);
    let last = page_count(found.len());
    let current = view.page.clamp(1, last);
    let shown = found
        .iter()
        .skip(current.saturating_sub(1).saturating_mul(PER_PAGE))
        .take(PER_PAGE);
    let mut grid = String::with_capacity(PER_PAGE.saturating_mul(1024));
    for product in shown {
        product_card(&mut grid, product, view);
    }
    if found.is_empty() {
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
<form class="search-box product-search-form" action="/{path}" method="get"><input type="hidden" name="token" value="{token}"><input type="hidden" name="lang" value="{lang}"><div class="search-input-wrapper"><div class="search-input-box"><button type="submit" class="search-icon-btn">{search_icon}</button><input type="text" name="q" class="search-input" value="{query}" placeholder="{search}" autocomplete="off" maxlength="{MAX_QUERY_CHARS}"></div></div></form>
<div class="rn-products-grid"><div class="category-products-list"><ul class="scrollstyle category-products">{grid}</ul>{pages}</div></div>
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
        path = view.path,
        query = escape(view.query),
        pages = pagination(view, current, last),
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
            page: 1,
            query: "",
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
            let full = format!(r#"data-id="1" class="{class} active""#);
            let empty = format!(r#"data-id="2" class="{class}""#);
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

    /// The cards of a rendered page.
    fn cards(html: &str) -> usize {
        html.matches(r#"<li class="product-item "#).count()
    }

    /// The page links of a rendered page: (target page, label, class) in their order.
    fn page_links(html: &str) -> Vec<(usize, String, String)> {
        let Some(start) = html.find(r#"<ul class="pagination">"#) else {
            return Vec::new();
        };
        let list = &html[start..];
        let list = &list[..list.find("</ul>").unwrap_or(list.len())];
        list.split(r#"<li><a data-page=""#)
            .skip(1)
            .map(|link| {
                let page = link
                    .split('"')
                    .next()
                    .unwrap_or_default()
                    .parse()
                    .unwrap_or(0);
                let class = link
                    .split(r#" class=""#)
                    .nth(1)
                    .and_then(|c| c.split('"').next())
                    .unwrap_or_default()
                    .to_owned();
                let label = link
                    .split('>')
                    .nth(1)
                    .and_then(|l| l.split('<').next())
                    .unwrap_or_default()
                    .to_owned();
                (page, label, class)
            })
            .collect()
    }

    fn link(page: usize, label: &str, class: &str) -> (usize, String, String) {
        (page, label.to_owned(), class.to_owned())
    }

    /// The official listing pages: twelve cards, then First, Previous, the pages from the open one - 3 to
    /// + 3, Next and Last; the ends are disabled where they lead nowhere.
    #[test]
    fn a_page_shows_twelve_cards_and_the_official_page_links() {
        let product = product();
        // The official home page: 27 pages, six cards on the last.
        let many = vec![&product; 26 * PER_PAGE + 6];
        let mut view = view(&many, Lang::Turkish);
        let html = render(&view);
        assert_eq!(cards(&html), 12);
        assert_eq!(
            page_links(&html),
            [
                link(1, "İlk", "disabled"),
                link(1, "Önceki", "disabled"),
                link(1, "1", "active"),
                link(2, "2", ""),
                link(3, "3", ""),
                link(4, "4", ""),
                link(2, "Sonraki", ""),
                link(27, "Son", ""),
            ]
        );
        assert!(html.contains(r#"href="/pets?token=tok&amp;lang=tr&amp;page=2""#));
        view.page = 14;
        let middle: Vec<usize> = page_links(&render(&view)).iter().map(|l| l.0).collect();
        assert_eq!(middle, [1, 13, 11, 12, 13, 14, 15, 16, 17, 15, 27]);
        // Beyond the last page: the last, with its six cards.
        for page in [27, 99, usize::MAX] {
            view.page = page;
            let html = render(&view);
            assert_eq!(cards(&html), 6, "{page}");
            let links = page_links(&html);
            assert_eq!(links.first(), Some(&link(1, "İlk", "")), "{page}");
            assert_eq!(links.last(), Some(&link(27, "Son", "disabled")), "{page}");
            assert!(links.contains(&link(27, "27", "active")), "{page}");
        }
        view.page = 0;
        assert_eq!(cards(&render(&view)), 12);
        // A list of one page has no page links (the official Pets page).
        let one_page = vec![&product; PER_PAGE];
        let html = render(&super::tests::view(&one_page, Lang::Turkish));
        assert_eq!(cards(&html), PER_PAGE);
        assert!(page_links(&html).is_empty() && !html.contains("pagination"));
    }

    /// One link of the official pagination with our own query: `numbered` adds the page number.
    fn official_link(page: usize, label: &str, class: &str, numbered: bool) -> String {
        let number = if numbered {
            format!("&amp;page={page}")
        } else {
            String::new()
        };
        let class = if class.is_empty() {
            String::new()
        } else {
            format!(r#" class="{class}""#)
        };
        format!(
            r#"<li><a data-page="{page}" href="/?token=tok&amp;lang=tr{number}"{class}>{label}</a></li>"#
        )
    }

    /// The official home page's links (user, 2026-12-24), page 1 and the middle page 14 of 27: the same
    /// list items, classes, `data-page`s and window; First, and Previous on page 1, without a number.
    #[test]
    fn the_page_links_have_the_official_shape() {
        let product = product();
        let many = vec![&product; 26 * PER_PAGE + 6];
        let mut view = view(&many, Lang::Turkish);
        view.path = "";
        let mut first = String::from(r#"<ul class="pagination">"#);
        first.push_str(&official_link(1, "İlk", "disabled", false));
        first.push_str(&official_link(1, "Önceki", "disabled", false));
        first.push_str(&official_link(1, "1", "active", true));
        for page in 2..=4 {
            first.push_str(&official_link(page, &page.to_string(), "", true));
        }
        first.push_str(&official_link(2, "Sonraki", "", true));
        first.push_str(&official_link(27, "Son", "", true));
        first.push_str("</ul>");
        assert!(render(&view).contains(&first), "{first}");
        view.page = 14;
        let mut middle = String::from(r#"<ul class="pagination">"#);
        middle.push_str(&official_link(1, "İlk", "", false));
        middle.push_str(&official_link(13, "Önceki", "", true));
        for page in 11..=17 {
            let class = if page == 14 { "active" } else { "" };
            middle.push_str(&official_link(page, &page.to_string(), class, true));
        }
        middle.push_str(&official_link(15, "Sonraki", "", true));
        middle.push_str(&official_link(27, "Son", "", true));
        middle.push_str("</ul>");
        assert!(render(&view).contains(&middle), "{middle}");
    }

    /// One item of the official column (user, 2026-12-24) in our markup: picture; name, heart and cart
    /// button; the price link with the old price, the price and the currency; the full name in the links.
    #[test]
    fn a_popular_item_has_the_official_shape() {
        let mut item = product();
        item.id = CashShopProductId(7);
        item.name = "Complete Premium(Farm/XP/Battle) <x>".to_owned();
        item.price = 550;
        item.old_price = Some(600);
        let favourites = BTreeSet::from([item.id]);
        let one = [&item];
        let mut view = view(&one, Lang::English);
        view.favourites = &favourites;
        let full = "Complete Premium(Farm/XP/Battle) &lt;x&gt;";
        let data = format!(r#"data-id="7" data-name="{full}" data-price="550""#);
        let expected = format!(
            r#"<div class="rn-popular-item"><div class="rn-popular-img"><img src="/images/a.png" loading="lazy" alt=""></div><div class="rn-popular-info"><span class="rn-popular-name">Complete Premium(Farm/XP/B..</span><div class="rn-popular-actions"><a href="javascript:;" data-type="favorite" data-id="7" class="rn-fav-btn active" title="Favourite" onclick="shopFavourite(this)">{heart}</a><a href="javascript:;" {data} onclick="shopCartAdd(this)" class="rn-cart-btn">{cart}</a></div></div><a href="javascript:;" {data} onclick="shopBuy(this)" class="rn-popular-price"><s class="rn-old-price">600</s><span class="rn-current-price">550</span><i class="cash-icon rn-currency-icon"></i></a></div>"#,
            heart = icon("heart"),
            cart = icon("cart"),
        );
        let html = render(&view);
        assert!(html.contains(&expected), "{html}");
        // Without an old price the struck-out element stays, empty, like the official one.
        item.old_price = None;
        let one = [&item];
        let html = render(&super::tests::view(&one, Lang::English));
        let struck = r#"<s class="rn-old-price"></s><span class="rn-current-price">550</span>"#;
        assert!(html.contains(struck));
    }

    #[test]
    fn the_search_keeps_the_names_that_hold_it_and_its_page_links_keep_it() {
        let named = |id: i32, name: &str| CashShopProduct {
            id: CashShopProductId(id),
            name: name.to_owned(),
            ..product()
        };
        let (red, blue, kitty) = (
            named(1, "Red Cape"),
            named(2, "Blue CAPE"),
            named(3, "Kitty"),
        );
        let products = [&red, &blue, &kitty];
        let mut view = view(&products, Lang::English);
        view.query = " cape ";
        let html = render(&view);
        assert_eq!(cards(&html), 2);
        assert!(
            html.contains("product-item product-1\"") && html.contains("product-item product-2\"")
        );
        assert!(!html.contains("product-item product-3\""));
        view.query = "nothing";
        let html = render(&view);
        assert_eq!(cards(&html), 0);
        assert!(html.contains("There is no product to show here."));
        // Many found: the page links carry the search, the form shows it escaped.
        let odd = named(4, "a b&\"c box");
        let odds = vec![&odd; PER_PAGE + 1];
        let mut view = super::tests::view(&odds, Lang::English);
        view.query = "a b&\"c";
        let html = render(&view);
        assert!(html.contains(r#"value="a b&amp;&quot;c""#));
        assert!(html.contains(r#"&amp;page=2&amp;q=a%20b%26%22c""#));
        assert_eq!(
            page_links(&html).len(),
            6,
            "vacuum guard: First, Previous, 1, 2, Next, Last"
        );
        assert!(html.contains(
            r#"<form class="search-box product-search-form" action="/pets" method="get">"#
        ));
        assert!(html.contains(r#"<input type="hidden" name="token" value="tok">"#));
    }

    #[test]
    fn the_popular_column_cuts_a_long_name_like_the_official_one() {
        assert_eq!(
            popular_name("Complete Premium(Farm/XP/Battle)"),
            "Complete Premium(Farm/XP/B.."
        );
        let whole = "Aerothorn Wings (Defense)x";
        assert_eq!(whole.chars().count(), POPULAR_NAME_CHARS);
        assert_eq!(popular_name(whole), whole);
        assert_eq!(
            popular_name("Çok uzun bir ürün adı burada ğüş"),
            "Çok uzun bir ürün adı bura.."
        );
        let mut product = product();
        product.name = "Complete Premium(Farm/XP/Battle)".to_owned();
        let html = render(&view(&[&product], Lang::English));
        let shown = r#"<span class="rn-popular-name">Complete Premium(Farm/XP/B..</span>"#;
        assert!(html.contains(shown));
        assert!(html.contains(r#"data-name="Complete Premium(Farm/XP/Battle)""#));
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
