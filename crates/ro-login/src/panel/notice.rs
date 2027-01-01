//! What a form came to, as the next page says it (our own texts, `guessed`).

use std::time::Duration;

use ro_db::character_export::ExportRefusal;

use super::gateway::PanelFailure;
use super::lang::Lang;

/// The outcome of a form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Notice {
    PasswordChanged,
    /// The account was made on the registration page (K308 (8)).
    Registered,
    SealChanged,
    ResetAsked,
    ResetStopped,
    GiftRefused,
    /// A character on its way was taken back.
    CharacterBack,
    /// A character came from another account.
    CharacterCame,
    /// The transfer code is worth nothing.
    WrongCode,
    /// Too many wrong transfer codes.
    CodeWait,
    /// The present account password was wrong.
    WrongPassword,
    /// Too many wrong account passwords.
    PasswordWait,
    /// The two new passwords differ.
    NotTheSame,
    /// The new password is the old one.
    SameAsBefore,
    /// The new account password breaks [`super::MIN_PASSWORD_CHARS`] or the game's field.
    BadPassword,
    /// The new protection password is not 4 to 9 digits.
    BadSealPassword,
    /// The box that confirms was not ticked.
    NotConfirmed,
    /// Too many requests, or too many password checks at once.
    Busy,
    /// The given e-mail address is not one (K309 (4)).
    BadEmail,
    /// The account has an e-mail address already.
    HasEmail,
    /// Too many confirmation mails for the account.
    EmailMailsWait,
    /// The confirmation mail is on its way.
    EmailMailed,
    /// A new 2FA secret waits for its first code (K412 (2)).
    TwoFactorStarted,
    /// 2FA is on.
    TwoFactorEnabled,
    /// 2FA is off.
    TwoFactorDisabled,
    /// The code of the pending secret is wrong.
    WrongTwoFactorCode,
    /// Too many wrong codes of the pending secret.
    TwoFactorCodeWait,
    /// A 2FA code is not six digits.
    BadTwoFactorCode,
    /// The server has no TOTP key: 2FA is not offered.
    TwoFactorUnavailable,
    Failed(PanelFailure),
}

impl Notice {
    /// The change was made.
    pub(super) const fn is_good(self) -> bool {
        matches!(
            self,
            Self::PasswordChanged
                | Self::Registered
                | Self::SealChanged
                | Self::ResetAsked
                | Self::ResetStopped
                | Self::GiftRefused
                | Self::CharacterBack
                | Self::CharacterCame
                | Self::EmailMailed
                | Self::TwoFactorStarted
                | Self::TwoFactorEnabled
                | Self::TwoFactorDisabled
        )
    }

    /// The text for the page.
    pub(super) fn text(self, lang: Lang) -> String {
        let fixed = |en, tr| lang.of(en, tr).to_owned();
        let waiting = |en, tr, wait: Duration| {
            format!(
                "{} {} {}.",
                lang.of(en, tr),
                lang.of("Try again in", "Tekrar deneme süresi:"),
                lang.wait(wait)
            )
        };
        match self {
            Self::PasswordChanged => fixed(
                "Your account password was changed. Every other login of this account has ended, in the game too.",
                "Hesap şifren değiştirildi. Bu hesabın oyundaki ve paneldeki bütün diğer oturumları kapatıldı.",
            ),
            Self::Registered => fixed(
                "Your account was created. Log in to the game with its name and password.",
                "Hesabın oluşturuldu. Oyuna bu hesap adı ve şifreyle giriş yap.",
            ),
            Self::SealChanged => fixed(
                "Your item protection password was changed. It works in the game at once.",
                "Eşya koruma şifren değiştirildi. Oyunda hemen geçerlidir.",
            ),
            Self::ResetAsked => fixed(
                "The reset of your item protection password was requested.",
                "Eşya koruma şifresinin sıfırlanması istendi.",
            ),
            Self::ResetStopped => fixed(
                "The reset was stopped. If you did not ask for it, somebody knows your account password: change it now.",
                "Sıfırlama durduruldu. Bunu sen istemediysen birisi hesap şifreni biliyor: şifreni hemen değiştir.",
            ),
            Self::GiftRefused => fixed(
                "You refused the gift. The Rise Cash went back to the giver.",
                "Hediyeyi reddettin. Rise Cash gönderene geri verildi.",
            ),
            Self::CharacterBack => fixed(
                "The character is yours again. Its code is worth nothing now.",
                "Karakter yeniden senin. Kodu artık geçersiz.",
            ),
            Self::CharacterCame => fixed(
                "The character is on your account now.",
                "Karakter artık senin hesabında.",
            ),
            Self::WrongCode => fixed(
                "This code is not valid: it is mistyped, used, taken back or too old.",
                "Bu kod geçerli değil: yanlış yazılmış, kullanılmış, geri alınmış veya süresi geçmiş.",
            ),
            Self::CodeWait => fixed(
                "Too many wrong codes. Try again in an hour.",
                "Çok fazla yanlış kod girildi. Bir saat sonra tekrar dene.",
            ),
            Self::WrongPassword => fixed(
                "Your present account password is wrong. Nothing was changed.",
                "Şu anki hesap şifren yanlış. Hiçbir şey değiştirilmedi.",
            ),
            Self::PasswordWait => fixed(
                "Too many attempts. Please wait a few minutes and try again.",
                "Çok fazla deneme yapıldı. Lütfen birkaç dakika bekleyip tekrar dene.",
            ),
            Self::NotTheSame => fixed(
                "The two new passwords are not the same.",
                "İki yeni şifre aynı değil.",
            ),
            Self::SameAsBefore => fixed(
                "The new password is the old one.",
                "Yeni şifre eskisiyle aynı.",
            ),
            Self::BadPassword => fixed(
                "The new account password needs 6 to 64 characters.",
                "Yeni hesap şifresi 6 ile 64 karakter arasında olmalı.",
            ),
            Self::BadSealPassword => fixed(
                "The item protection password has 4 to 9 digits.",
                "Eşya koruma şifresi 4 ile 9 rakamdan oluşur.",
            ),
            Self::NotConfirmed => fixed(
                "Tick the box to confirm. Nothing was changed.",
                "Onaylamak için kutuyu işaretle. Hiçbir şey değiştirilmedi.",
            ),
            Self::Busy => fixed(
                "Too many requests at once. Nothing was changed. Try again in a moment.",
                "Aynı anda çok fazla istek var. Hiçbir şey değiştirilmedi. Birazdan tekrar dene.",
            ),
            Self::BadEmail => fixed(
                "This is not an e-mail address. Nothing was sent.",
                "Bu bir e-posta adresi değil. Hiçbir şey gönderilmedi.",
            ),
            Self::HasEmail => fixed(
                "This account has an e-mail address already. It cannot be changed here.",
                "Bu hesabın zaten bir e-posta adresi var. Burada değiştirilemez.",
            ),
            Self::EmailMailsWait => fixed(
                "Too many confirmation mails for this account. Try again in an hour.",
                "Bu hesap için çok fazla onay e-postası gönderildi. Bir saat sonra tekrar dene.",
            ),
            Self::EmailMailed => fixed(
                "A mail with a link went to the address. Open the link within 24 hours to confirm it; until then the account keeps no address. Look in the spam folder too.",
                "Verdiğin adrese bağlantı içeren bir e-posta gönderildi. Onaylamak için bağlantıyı 24 saat içinde aç; o zamana kadar hesaba adres kaydedilmez. İstenmeyen klasörüne de bak.",
            ),
            Self::TwoFactorStarted => fixed(
                "A new 2FA key was made. Add it to your authenticator app and type the app's code below to switch 2FA on.",
                "Yeni bir 2FA anahtarı oluşturuldu. Anahtarı doğrulama uygulamana ekle ve 2FA'yı açmak için uygulamanın gösterdiği kodu aşağıya yaz.",
            ),
            Self::TwoFactorEnabled => fixed(
                "2FA is on. Locking and unlocking items in the game now asks its 6-digit code. Your game session was ended.",
                "2FA açıldı. Oyunda eşya kilitleme ve kilit açma artık 6 haneli kodu ister. Oyundaki oturumun kapatıldı.",
            ),
            Self::TwoFactorDisabled => fixed(
                "2FA is off. Locking and unlocking items asks the item protection password again.",
                "2FA kapatıldı. Eşya kilitleme ve kilit açma yeniden eşya koruma şifresini ister.",
            ),
            Self::WrongTwoFactorCode => fixed(
                "The code is wrong. Check that your phone's clock is right and type the code the app shows now.",
                "Kod yanlış. Telefonunun saatinin doğru olduğundan emin ol ve uygulamanın şu an gösterdiği kodu yaz.",
            ),
            Self::TwoFactorCodeWait => fixed(
                "Too many wrong codes. Try again in an hour.",
                "Çok fazla yanlış kod girildi. Bir saat sonra tekrar dene.",
            ),
            Self::BadTwoFactorCode => {
                fixed("A 2FA code has 6 digits.", "2FA kodu 6 rakamdan oluşur.")
            }
            Self::TwoFactorUnavailable => fixed(
                "Two-factor authentication is not available on this server.",
                "İki aşamalı doğrulama bu sunucuda kullanılamıyor.",
            ),
            Self::Failed(failure) => match failure {
                PanelFailure::AccountGone => {
                    fixed("Please log in again.", "Lütfen tekrar giriş yap.")
                }
                PanelFailure::WrongSealPassword(wait) if wait.is_zero() => fixed(
                    "Your old item protection password is wrong. Nothing was changed.",
                    "Eski eşya koruma şifren yanlış. Hiçbir şey değiştirilmedi.",
                ),
                PanelFailure::WrongSealPassword(wait) => waiting(
                    "Your old item protection password is wrong.",
                    "Eski eşya koruma şifren yanlış.",
                    wait,
                ),
                PanelFailure::SealWait(wait) => waiting(
                    "Too many wrong item protection passwords or 2FA codes.",
                    "Çok fazla yanlış eşya koruma şifresi veya 2FA kodu girildi.",
                    wait,
                ),
                PanelFailure::WrongTwoFactorCode(wait) if wait.is_zero() => fixed(
                    "The 2FA code is wrong or was used already. Nothing was changed.",
                    "2FA kodu yanlış veya daha önce kullanılmış. Hiçbir şey değiştirilmedi.",
                ),
                PanelFailure::WrongTwoFactorCode(wait) => waiting(
                    "The 2FA code is wrong or was used already.",
                    "2FA kodu yanlış veya daha önce kullanılmış.",
                    wait,
                ),
                PanelFailure::TwoFactorChanged => fixed(
                    "The 2FA stands differently by now. Look at this page again.",
                    "2FA'nın durumu değişti. Bu sayfaya yeniden bak.",
                ),
                PanelFailure::NoSealPassword => fixed(
                    "This account has no item protection password yet. It is created in the game when you protect your first item.",
                    "Bu hesabın henüz eşya koruma şifresi yok. Oyunda ilk eşyanı koruduğunda oluşturulur.",
                ),
                // K374 (3): the change that lost a race against another session's; our own text
                // (`guessed`).
                PanelFailure::SealChangedMeanwhile => fixed(
                    "The item protection password was changed meanwhile. Nothing was changed. Try again.",
                    "Eşya koruma şifresi bu arada değişti. Hiçbir şey değiştirilmedi. Tekrar dene.",
                ),
                PanelFailure::Reset => fixed(
                    "The reset stands differently by now. Look at this page again.",
                    "Sıfırlamanın durumu değişti. Bu sayfaya yeniden bak.",
                ),
                PanelFailure::GiftGone => fixed(
                    "This gift does not wait any more.",
                    "Bu hediye artık beklemiyor.",
                ),
                PanelFailure::Transfer(refusal) => transfer_text(lang, refusal),
                PanelFailure::OutcomeUnknown => fixed(
                    "The change was not confirmed. Look at the history before you try again.",
                    "Değişiklik onaylanmadı. Tekrar denemeden önce geçmişe bak.",
                ),
                PanelFailure::Unavailable => fixed(
                    "The panel is not available right now. Try again later.",
                    "Panel şu anda kullanılamıyor. Daha sonra tekrar dene.",
                ),
            },
        }
    }
}

/// Why a character is not transferred. Nothing was changed.
fn transfer_text(lang: Lang, refusal: ExportRefusal) -> String {
    let text = match refusal {
        ExportRefusal::TooSoon(free) => {
            return format!(
                "{} {}.",
                lang.of(
                    "The character was transferred lately. It can be transferred again from",
                    "Karakter kısa süre önce aktarıldı. Yeniden aktarılabileceği zaman:"
                ),
                lang.time(free)
            );
        }
        ExportRefusal::NotYours => lang.of(
            "This cannot be done with these accounts.",
            "Bu işlem bu hesaplarla yapılamaz.",
        ),
        ExportRefusal::InTheGame => lang.of(
            "The character is in the game. Log out first.",
            "Karakter oyunda. Önce oyundan çık.",
        ),
        ExportRefusal::UnderWay => lang.of(
            "This character is on its way already.",
            "Bu karakter zaten yolda.",
        ),
        ExportRefusal::NoScroll => lang.of(
            "The character has no Export Character Scroll in its bag.",
            "Karakterin çantasında Export Character Scroll yok.",
        ),
        ExportRefusal::InAClan => lang.of(
            "The character is in a clan. It has to leave it first.",
            "Karakter bir klanda. Önce klandan ayrılmalı.",
        ),
        ExportRefusal::OnTheMarket => lang.of(
            "The character has goods or money on the market. Take them first.",
            "Karakterin pazarda malı veya parası var. Önce onları al.",
        ),
        ExportRefusal::SomethingWaits => lang.of(
            "Rewards or gifts wait for the character. Take or refuse them first.",
            "Karakteri bekleyen ödül veya hediye var. Önce onları al ya da reddet.",
        ),
        ExportRefusal::LockedItem => lang.of(
            "The character holds a locked or rented item.",
            "Karakterde kilitli veya kiralık bir eşya var.",
        ),
        ExportRefusal::TooManySoulbound => lang.of(
            "The character holds more than one soulbound item.",
            "Karakterde birden fazla soulbound eşya var.",
        ),
        ExportRefusal::Punished => lang.of(
            "A punished character cannot be transferred.",
            "Cezalı bir karakter aktarılamaz.",
        ),
        ExportRefusal::King => lang.of(
            "A king or a candidate cannot be transferred.",
            "Kral veya kral adayı aktarılamaz.",
        ),
        ExportRefusal::NoSuchCode => lang.of(
            "This character is not on its way.",
            "Bu karakter yolda değil.",
        ),
        ExportRefusal::OwnAccount => lang.of(
            "This account gave the character itself. Take it back instead.",
            "Karakteri bu hesap verdi. Bunun yerine geri al.",
        ),
        ExportRefusal::OtherNation => lang.of(
            "This account needs a character of the same nation first, and none of the other one.",
            "Bu hesapta önce aynı ırktan bir karakter olmalı, diğer ırktan olmamalı.",
        ),
        ExportRefusal::NoFreePlace => lang.of(
            "This account has no free place for a character.",
            "Bu hesapta boş karakter yeri yok.",
        ),
    };
    text.to_owned()
}
