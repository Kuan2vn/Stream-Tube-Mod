//! Interface language, independent of the language requested from YouTube.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::{Display, Write};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub enum AppLanguage {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "es-419")]
    SpanishLatinAmerica,
    #[serde(rename = "ru")]
    Russian,
    #[serde(rename = "fr")]
    French,
    #[serde(rename = "az")]
    Azerbaijani,
    #[serde(rename = "uk")]
    Ukrainian,
    #[serde(rename = "kk")]
    Kazakh,
    #[serde(rename = "de")]
    German,
    #[serde(rename = "tr")]
    Turkish,
    #[serde(rename = "vi")]
    Vietnamese,
    #[serde(rename = "ja")]
    Japanese,
    #[serde(rename = "zh-CN")]
    ChineseSimplified,
    #[serde(rename = "zh-TW")]
    ChineseTraditional,
    #[serde(rename = "ar")]
    Arabic,
    #[serde(rename = "pl")]
    Polish,
    #[serde(rename = "pt")]
    PortugueseBrazil,
}

impl AppLanguage {
    pub const OPTIONS: &[(Self, &str)] = &[
        (Self::English, "English"),
        (Self::Azerbaijani, "Azərbaycanca"),
        (Self::German, "Deutsch"),
        (Self::SpanishLatinAmerica, "Español (Latinoamérica)"),
        (Self::French, "Français"),
        (Self::Turkish, "Türkçe"),
        (Self::Vietnamese, "Tiếng Việt"),
        (Self::Russian, "Русский"),
        (Self::Ukrainian, "Українська"),
        (Self::Kazakh, "Қазақша"),
        (Self::Arabic, "العربية"),
        (Self::Polish, "Polski"),
        (Self::Japanese, "日本語"),
        (Self::ChineseSimplified, "简体中文"),
        (Self::ChineseTraditional, "繁體中文"),
        (Self::PortugueseBrazil, "Português (Brasil)"),
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::SpanishLatinAmerica => "es-419",
            Self::Arabic => "ar",
            Self::Russian => "ru",
            Self::French => "fr",
            Self::Azerbaijani => "az",
            Self::Ukrainian => "uk",
            Self::Kazakh => "kk",
            Self::German => "de",
            Self::Turkish => "tr",
            Self::Vietnamese => "vi",
            Self::Japanese => "ja",
            Self::ChineseSimplified => "zh-CN",
            Self::ChineseTraditional => "zh-TW",
            Self::Polish => "pl",
            Self::PortugueseBrazil => "pt",
        }
    }

    fn catalog(self) -> Option<&'static Catalog> {
        static ES_419: Catalog = Catalog::new(include_str!("i18n/locales/es-419.json"));
        static AR: Catalog = Catalog::new(include_str!("i18n/locales/ar.json"));
        static RU: Catalog = Catalog::new(include_str!("i18n/locales/ru.json"));
        static FR: Catalog = Catalog::new(include_str!("i18n/locales/fr.json"));
        static AZ: Catalog = Catalog::new(include_str!("i18n/locales/az.json"));
        static UK: Catalog = Catalog::new(include_str!("i18n/locales/uk.json"));
        static KK: Catalog = Catalog::new(include_str!("i18n/locales/kk.json"));
        static DE: Catalog = Catalog::new(include_str!("i18n/locales/de.json"));
        static TR: Catalog = Catalog::new(include_str!("i18n/locales/tr.json"));
        static VI: Catalog = Catalog::new(include_str!("i18n/locales/vi.json"));
        static JA: Catalog = Catalog::new(include_str!("i18n/locales/ja.json"));
        static ZH_CN: Catalog = Catalog::new(include_str!("i18n/locales/zh-CN.json"));
        static ZH_TW: Catalog = Catalog::new(include_str!("i18n/locales/zh-TW.json"));
        static PL: Catalog = Catalog::new(include_str!("i18n/locales/pl.json"));
        static PT_BR: Catalog = Catalog::new(include_str!("i18n/locales/pt.json"));

        Some(match self {
            Self::English => return None,
            Self::SpanishLatinAmerica => &ES_419,
            Self::Arabic => &AR,
            Self::Russian => &RU,
            Self::French => &FR,
            Self::Azerbaijani => &AZ,
            Self::Ukrainian => &UK,
            Self::Kazakh => &KK,
            Self::German => &DE,
            Self::Turkish => &TR,
            Self::Vietnamese => &VI,
            Self::Japanese => &JA,
            Self::ChineseSimplified => &ZH_CN,
            Self::ChineseTraditional => &ZH_TW,
            Self::Polish => &PL,
            Self::PortugueseBrazil => &PT_BR,
        })
    }

    fn translate(self, source: &str) -> &str {
        // the catalog repeats the English text where it has no translation
        let found = self.catalog().and_then(|catalog| catalog.messages().get(source)).filter(|found| *found != source);
        if let Some(found) = found {
            return found.as_str();
        }
        if self == Self::Vietnamese {
            if let Some(extra) = vi_custom_extra(source) {
                return extra;
            }
        }
        source
    }
}

/// Vietnamese translations for custom mod UI labels (kept separate so `vi.json`
/// stays 1:1 with upstream's catalog keys for clean rebases).
fn vi_custom_extra(source: &str) -> Option<&'static str> {
    Some(match source {
        "Sleep timer" => "Hẹn giờ tắt",
        "Size and position" => "Kích thước và vị trí",
        "Position" => "Vị trí",
        "Beside" => "Bên cạnh",
        "Below" => "Bên dưới",
        "Floating" => "Nổi",
        "Messages" => "Tin nhắn",
        "Panel width" => "Độ rộng khung",
        "Small" => "Nhỏ",
        "Standard" => "Mặc định",
        "Large" => "Rộng",
        "Text and picture size" => "Cỡ chữ và ảnh",
        "Clear the list" => "Xoá danh sách phát này",
        "Show the whole picture" => "Xem lại toàn bộ hình",
        "The wheel with Ctrl, or a pinch on the touchpad, always zooms: the picture over the video, the page elsewhere" => "Ctrl + lăn chuột, hoặc chụm hai ngón trên touchpad, luôn dùng để phóng to: hình nếu ở trên video, cả trang nếu ở chỗ khác",
        "End of video" => "Hết video này",
        "{0} min" => "{0} phút",
        "Sleep timer: playback paused" => "Hẹn giờ tắt: đã tạm dừng phát",
        "Reopen last session's tabs" => "Mở lại các thẻ lần trước",
        "Bring back the tabs that were open when Stream Tube closed. Each one loads when you go to it" => "Mở lại những thẻ đang mở khi đóng Stream Tube. Thẻ nào bấm vào mới tải nên không làm nặng máy",
        "Open in an Incognito tab" => "Mở trong thẻ ẩn danh",
        "Open as {0}" => "Mở bằng tài khoản {0}",
        "Open with another account" => "Mở bằng tài khoản khác",
        "Warm orange" => "Cam ấm",
        "Back" => "Quay lại",
        "Forward" => "Tiến tới",
        "Refresh" => "Tải lại",
        "Drag to resize, double-click to reset" => "Kéo để đổi độ rộng, bấm đúp để về mặc định",
        "Menu" => "Trình đơn",
        // settings: sections and the headings in them
        "Appearance" => "Giao diện",
        "Playback" => "Phát video",
        "Mini player & background" => "Cửa sổ nhỏ & phát nền",
        "Captions" => "Phụ đề",
        "Watching" => "Xem video",
        "YouTube content" => "Nội dung YouTube",
        "System" => "Hệ thống",
        "Privacy & data" => "Riêng tư & dữ liệu",
        "Account" => "Tài khoản",
        "Language and region" => "Ngôn ngữ và khu vực",
        "Tabs" => "Thẻ",
        "Window and start" => "Cửa sổ và khởi động",
        "Theme and text" => "Màu và chữ",
        "Thumbnails" => "Ảnh thu nhỏ",
        "Motion and scrolling" => "Chuyển động và cuộn trang",
        "Animations" => "Hiệu ứng chuyển động",
        "Short fades when pages, menus and controls come and go" => "Mờ dần ngắn khi trang, menu và nút điều khiển hiện ra hoặc ẩn đi",
        "Progress bar" => "Thanh tiến trình",
        "Controls" => "Nút điều khiển",
        "Layout" => "Bố cục",
        "Picture quality" => "Chất lượng hình",
        "Speed and sound" => "Tốc độ và âm thanh",
        "What plays next" => "Phát tiếp",
        "Performance" => "Hiệu năng",
        "Mini player" => "Trình phát thu nhỏ",
        "Picture-in-picture" => "Hình trong hình",
        "Minimized window" => "Khi thu nhỏ cửa sổ",
        "Text" => "Chữ",
        "Background, outline and shadow" => "Nền, viền và bóng",
        "What to do with each part" => "Xử lý từng loại đoạn",
        "DeArrow and dislikes" => "DeArrow và lượt không thích",
        "What to hide" => "Những thứ muốn ẩn",
        "Mini player while scrolling" => "Thu nhỏ trình phát khi cuộn trang",
        "Show the mini player when you scroll past the video on the watch page" => "Hiện trình phát thu nhỏ khi bạn cuộn qua video ở trang xem",
        "A × in the top-right corner hides a video, with a moment to undo it" => "Nút × ở góc trên bên phải sẽ ẩn video, và bạn có vài giây để hoàn tác",
        "Progress bar style" => "Kiểu thanh tiến trình",
        "Point at one to see it move. Import adds a .zip of bars, or GIFs of your own" => "Đưa chuột vào từng kiểu để xem nó chuyển động. Nút Nhập thêm cả gói .zip hoặc ảnh GIF của riêng bạn",
        "Import…" => "Nhập…",
        "Lights when clicking and seeking" => "Hiệu ứng ánh sáng khi bấm và tua",
        "A click sends light both ways, a spot follows the pointer, dragging draws the light in, a new video starts with a sweep" => "Bấm vào thanh thì ánh sáng toả ra hai phía, đốm sáng đi theo chuột, kéo thì vệt sáng thu lại, sang video mới thì quét một lượt",
        "A .zip of progress bars, or pictures" => "Gói .zip thanh tiến trình, hoặc từng ảnh lẻ",
        "All pictures and the bar's settings in one .zip" => "Gom mọi ảnh và cài đặt của thanh vào một tệp .zip",
        "Progress bars added: {0}" => "Đã thêm {0} thanh tiến trình",
        "Progress bars added: {0}. Already here: {1}" => "Đã thêm {0} thanh tiến trình. Có sẵn từ trước: {1}",
        "Seconds over the bar when seeking" => "Hiện số giây trên thanh khi tua",
        "“+10” or “−10” over the handle after an arrow key" => "Số “+10” hoặc “−10” trên đầu thanh sau khi bấm phím mũi tên",
        "Smaller player" => "Thu nhỏ trình phát",
        "Normal player size" => "Trình phát cỡ thường",
        "The video takes less of the page and Up next gets larger pictures, as on youtube.com. Not in theater mode" => "Video chiếm ít chỗ hơn, còn cột Tiếp theo rộng hơn với ảnh lớn hơn, giống youtube.com. Không áp dụng ở chế độ rạp hát",
        "Hide" => "Ẩn",
        "Preview" => "Xem trước",
        "Real size. Point at it to see it move" => "Đúng kích cỡ thật. Đưa chuột vào để xem nó chuyển động",
        "Bar thickness" => "Độ dày của thanh",
        "Double-click for the normal size" => "Nhấp đúp để về kích cỡ bình thường",
        "Figure size" => "Độ to của hình",
        "The meme or the round handle" => "Hình meme hoặc nút tròn trên thanh",
        "Colours of the meme" => "Màu theo meme",
        "The played part takes the figure's colours instead of the app's" => "Phần đã phát lấy màu của hình thay vì màu của ứng dụng",
        "Progress bar effects" => "Hiệu ứng của thanh tiến trình",
        "The light, the moving scenes, and what flies off the meme" => "Ánh sáng, cảnh chuyển động trên thanh và những thứ bay ra từ meme",
        "Playlist beside the video in theater mode" => "Danh sách phát nằm cạnh video ở chế độ rạp hát",
        "It fills the right side, like the live chat. Otherwise it is below the video" => "Lấp hết cột bên phải giống chat trực tiếp. Tắt thì nằm dưới video",
        "Move below the video" => "Chuyển xuống dưới video",
        "Show beside the video" => "Đưa lên cạnh video",
        "Light trail" => "Vệt sáng",
        "Flowing colours" => "Dải màu chảy",
        "Neon tube" => "Đèn neon",
        "Wave" => "Gợn sóng",
        "Fire" => "Lửa",
        "Colours of the light" => "Màu ánh sáng",
        "For the glowing bars: light trail, flowing colours, neon, wave and fire" => "Cho các thanh phát sáng: vệt sáng, dải màu chảy, đèn neon, gợn sóng và lửa",
        "Brightness of the light" => "Độ sáng",
        "Length of the light" => "Độ dài vệt sáng",
        "How far it reaches back from the handle" => "Vệt sáng kéo dài bao xa phía sau đầu thanh",
        "App colour" => "Theo app",
        "Sunset" => "Hoàng hôn",
        "Aurora" => "Cực quang",
        "Sea" => "Biển nông",
        "Candy" => "Kẹo ngọt",
        "Violet" => "Tím mộng",
        "Young leaves" => "Lá non",
        "Embers" => "Than hồng",
        "Gold" => "Vàng kim",
        "Ice" => "Băng",
        "Your own" => "Tự chọn",
        "At the handle" => "Đầu thanh",
        "In the middle" => "Ở giữa",
        "At the start" => "Cuối vệt",
        "Colour" => "Màu",
        "Lightness" => "Độ nhạt",
        "Open the memes folder" => "Mở thư mục meme",
        "Classic" => "Cơ bản",
        "Rainbow" => "Cầu vồng",
        "Rocket" => "Tên lửa",
        "Rubber duck" => "Vịt cao su",
        "Long dachshund" => "Chó lạp xưởng",
        "Your own GIF" => "Ảnh GIF của bạn",
        "Choose another picture…" => "Chọn ảnh khác…",
        "Choose a picture or GIF" => "Chọn ảnh hoặc GIF",
        "This file can't be used. Choose a GIF, PNG, JPEG or WebP picture up to 20 MB" => "Không dùng được tệp này. Hãy chọn ảnh GIF, PNG, JPEG hoặc WebP không quá 20 MB",
        "Turn on Incognito" => "Bật chế độ ẩn danh",
        "You're incognito" => "Bạn đang ẩn danh",
        "Play Mix" => "Phát danh sách tổng hợp (Mix)",
        "Play related Mix playlist" => "Phát danh sách kết hợp (Mix) liên quan",
        "Switch back to video (A)" => "Chuyển lại chế độ video (A)",
        "Returned to {0}" => "Đã quay lại tài khoản {0}",
        "Switched to {0}" => "Đã chuyển sang {0}",
        "Removed {0}" => "Đã xóa {0}",
        "Add account" => "Thêm tài khoản",
        "YouTube accounts" => "Tài khoản YouTube",
        "Saved accounts" => "Tài khoản đã lưu",
        "Switch accounts anytime without signing out previous ones" => "Chuyển đổi tài khoản bất cứ lúc nào mà không đăng xuất tài khoản cũ",
        "Switch" => "Chuyển",
        "Active" => "Đang dùng",
        "System default" => "Mặc định hệ thống",
        "Preset" => "Có sẵn",
        "Interface font" => "Phông chữ giao diện",
        "Use any font installed on your computer (including UVN, UTM, etc.)" => "Dùng bất kỳ phông chữ nào đã cài trên máy (kể cả UVN, UTM...)",
        "Presets or any font installed on your computer (UVN, UTM, etc.)" => "Phông có sẵn hoặc bất kỳ phông chữ nào đã cài trên máy (UVN, UTM...)",
        "Caption bold" => "Phụ đề in đậm",
        "Bold" => "In đậm",
        "Caption italic" => "Phụ đề in nghiêng",
        "Italic" => "In nghiêng",
        "Solid box behind subtitles" => "Khung nền đặc sau phụ đề",
        "Caption outline" => "Viền chữ phụ đề",
        "Draw a border around subtitle letters" => "Vẽ viền bao quanh từng chữ phụ đề",
        "Outline thickness" => "Độ dày viền",
        "Outline color" => "Màu viền",
        "Outline opacity" => "Độ mờ viền",
        "Caption drop shadow" => "Đổ bóng chữ phụ đề",
        "Draw a drop shadow behind subtitle letters" => "Vẽ bóng đổ phía sau chữ phụ đề",
        "Shadow offset" => "Độ lệch đổ bóng",
        "Shadow color" => "Màu đổ bóng",
        "Shadow opacity" => "Độ mờ đổ bóng",
        "Filter fonts (e.g. UVN, UTM, Segoe)..." => "Lọc phông chữ (vd: UVN, UTM, Segoe)...",
        // upstream's strings it has no Vietnamese for yet; `vi.json` wins once it does
        "Pin tab" => "Ghim thẻ",
        "Unpin tab" => "Bỏ ghim thẻ",
        "Duplicate tab" => "Nhân đôi thẻ",
        "Reopen closed tab" => "Mở lại thẻ vừa đóng",
        "Close other tabs" => "Đóng các thẻ khác",
        "A at {0}. Mark B to repeat." => "A ở {0}. Đánh dấu B để lặp lại.",
        "A-B repeat is not available on live streams" => "Không thể lặp đoạn A-B khi xem trực tiếp",
        "A-B repeat off" => "Đã tắt lặp đoạn A-B",
        "More options" => "Tùy chọn khác",
        "Copy URL at {0}" => "Sao chép URL tại {0}",
        "Clear A-B repeat" => "Xóa đoạn lặp A-B",
        "B must come after A" => "B phải nằm sau A",
        "Mark A (start)" => "Đánh dấu A (điểm đầu)",
        "Mark A ({0})" => "Đánh dấu A ({0})",
        "Mark A first" => "Hãy đánh dấu A trước",
        "Mark B (end)" => "Đánh dấu B (điểm cuối)",
        "Mark B ({0})" => "Đánh dấu B ({0})",
        "Repeating {0} to {1}" => "Đang lặp lại từ {0} đến {1}",
        "Accounts" => "Tài khoản",
        "Muted" => "Đã tắt tiếng",
        "Remove from watch history" => "Xóa khỏi nhật ký xem",
        "Couldn't save the screenshot: {0}" => "Không lưu được ảnh chụp: {0}",
        "Screenshot saved to {0} and copied" => "Đã lưu ảnh chụp vào {0} và sao chép vào bộ nhớ tạm",
        "Unhide" => "Bỏ ẩn",
        "Hidden videos" => "Video đã ẩn",
        "Show hide button on video cards" => "Hiện nút ẩn trên thẻ video",
        "A × in the top-right corner hides a video, like \"Not interested\"" => "Nút × ở góc trên bên phải sẽ ẩn video, giống như \"Không quan tâm\"",
        "Group videos by day" => "Nhóm video theo ngày",
        "Force IPv4 for new requests. Turn this off if YouTube flags your IPv4 connection." => "Dùng IPv4 cho các yêu cầu mới. Hãy tắt nếu YouTube chặn kết nối IPv4 của bạn.",
        "YouTube-style Shorts layout" => "Bố cục Shorts kiểu YouTube",
        "Place channel info outside the video (like YouTube) with customizable controls" => "Đặt thông tin kênh ở ngoài video (giống YouTube), tùy chỉnh được các nút",
        "Edge navigation buttons" => "Nút chuyển ở mép màn hình",
        "Place the up/down Short buttons on the far right edge" => "Đặt nút lên/xuống của Shorts ở sát mép phải",
        "Show Subscribe button" => "Hiện nút Đăng ký",
        "Show Dislike button" => "Hiện nút Không thích",
        "Stop" => "Dừng",
        "Start" => "Bắt đầu",
        "Middle-click autoscroll" => "Tự cuộn bằng nút giữa chuột",
        "Hold the middle button and move the pointer to scroll, then release to stop. You can also middle-click to start and click again to stop." => "Giữ nút giữa và di chuyển con trỏ để cuộn, thả ra để dừng. Bạn cũng có thể nhấp nút giữa để bắt đầu rồi nhấp lần nữa để dừng.",
        "Always show tab bar" => "Luôn hiện thanh thẻ",
        "Tab bar" => "Thanh thẻ",
        "Where the tabs are" => "Vị trí thẻ",
        "In the toolbar they share one row with the buttons and the search box, in a window wide enough for it" => "Chung hàng: thẻ nằm cùng hàng với các nút và ô tìm kiếm nên đỡ được một hàng, khi cửa sổ đủ rộng",
        "On top" => "Trên cùng",
        "In the toolbar" => "Chung hàng",
        "On the left" => "Cột bên trái",
        "Hide the tab column" => "Tự ẩn cột thẻ",
        "While you don't use it. The button at the left of the toolbar opens it" => "Ẩn khi không dùng. Bấm nút ngoài cùng bên trái thanh công cụ để mở",
        "Leave the icons" => "Chừa biểu tượng",
        "Hide it all" => "Ẩn hẳn",
        "Never" => "Không ẩn",
        "Open the hidden tabs by hovering" => "Rê chuột để mở cột thẻ",
        "Rest the pointer on the window's left edge or on the icons. When off, only the button opens them" => "Đưa chuột vào mép trái cửa sổ hoặc vào dải biểu tượng. Khi tắt thì phải bấm nút mới mở",
        "Tab style" => "Kiểu thẻ",
        "Search videos" => "Tìm video",
        "Height of the tabs and the toolbar" => "Chiều cao thanh thẻ và thanh công cụ",
        "Space above the video" => "Khoảng trống phía trên video",
        "Between the toolbar and the video you watch" => "Giữa thanh công cụ và video đang xem",
        "Pills" => "Viên thuốc",
        "Underline" => "Gạch chân",
        "Blocks" => "Khối vuông",
        "Full width" => "Dàn đều",
        "Icons" => "Biểu tượng",
        "Show or hide the tabs" => "Hiện hoặc ẩn các thẻ",
        "Keep the tab bar visible even when only one tab is open" => "Vẫn hiện thanh thẻ khi chỉ mở một thẻ",
        "Use the wider player layout when opening a video" => "Dùng khung phát rộng khi mở video",
        "Show video title in player" => "Hiện tiêu đề trong trình phát",
        "Display the title in the upper-left corner of the player" => "Hiện tiêu đề ở góc trên bên trái của trình phát",
        "Crop the black bars of letterboxed films to fill an ultrawide screen, or zoom the picture. Z changes it while watching" => "Cắt viền đen của phim để lấp đầy màn hình siêu rộng, hoặc phóng to hình. Nhấn Z để đổi khi đang xem",
        "Remember speed across videos" => "Nhớ tốc độ phát giữa các video",
        "Show only YouTube playlists when saving" => "Chỉ hiện danh sách phát YouTube khi lưu",
        "Hide local playlists in the Save to playlist menu when signed in" => "Ẩn danh sách phát trên máy trong menu Lưu vào danh sách phát khi đã đăng nhập",
        "Move up" => "Chuyển lên",
        "Move down" => "Chuyển xuống",
        "Loop playlist" => "Lặp danh sách phát",
        "Read further ahead" => "Tải trước nhiều hơn",
        "Buffer about 20 minutes of the video instead of 40 seconds, so it keeps playing through a slow connection. Uses more memory; applies from the next video" => "Tải trước khoảng 20 phút video thay vì 40 giây để mạng chậm vẫn xem liền mạch. Tốn thêm bộ nhớ; áp dụng từ video tiếp theo",
        "Picture" => "Hình ảnh",
        "Preset effects" => "Hiệu ứng có sẵn",
        "Brighter" => "Sáng hơn",
        "Darker" => "Tối hơn",
        "Warm" => "Ấm",
        "Cool" => "Lạnh",
        "Sepia" => "Nâu cổ điển",
        "Tint strength" => "Độ đậm màu",
        "Brightness" => "Độ sáng",
        "Playback speed: scroll to change, click for normal" => "Tốc độ phát: cuộn để đổi, nhấp để về bình thường",
        "Speed button on the player" => "Nút tốc độ trên trình phát",
        "Shows the speed on the player bar; scroll over it to change, click for normal" => "Hiện tốc độ trên thanh điều khiển; cuộn trên nút để đổi, nhấp để về bình thường",
        "Picture button on the player" => "Nút hình ảnh trên trình phát",
        "Brightness and tint, with preset effects" => "Độ sáng và tông màu, có hiệu ứng sẵn",
        "Incognito mode is off" => "Đã tắt chế độ ẩn danh",
        "Incognito mode is on" => "Đã bật chế độ ẩn danh",
        "Paused while Incognito is on" => "Tạm dừng khi bật ẩn danh",
        "Playlists and history are hidden while Incognito is on." => "Danh sách phát và nhật ký được ẩn khi bật ẩn danh.",
        "Subscriptions are hidden while Incognito is on." => "Kênh đăng ký được ẩn khi bật ẩn danh.",
        "Turn off" => "Tắt",
        "Turn off Incognito" => "Tắt ẩn danh",
        "Turn off Incognito to chat" => "Tắt ẩn danh để trò chuyện",
        "Turn off Incognito to like or dislike videos" => "Tắt ẩn danh để thích hoặc không thích video",
        "Turn off Incognito to post comments" => "Tắt ẩn danh để bình luận",
        "Turn off Incognito to save videos to playlists" => "Tắt ẩn danh để lưu video vào danh sách phát",
        "Turn off Incognito to subscribe to channels" => "Tắt ẩn danh để đăng ký kênh",
        "Watch and search history are paused while Incognito is on." => "Nhật ký xem và tìm kiếm tạm dừng khi bật ẩn danh.",
        "YouTube blocked anonymous playback for this video. Turn off Incognito to play it with your account." => "YouTube chặn phát ẩn danh video này. Hãy tắt ẩn danh để xem bằng tài khoản của bạn.",
        "{0} · Paused while Incognito is on" => "{0} · Tạm dừng khi bật ẩn danh",
        "Delete downloaded installer after update" => "Xóa bộ cài sau khi cập nhật",
        "Frees disk space once the update finishes installing" => "Giải phóng ổ đĩa khi cập nhật xong",
        "Start with Windows" => "Khởi động cùng Windows",
        "Open Stream Tube in the notification area when you sign in to Windows" => "Mở Stream Tube ở khay hệ thống khi bạn đăng nhập Windows",
        "YouTube isn't translating captions right now, so these are the original ones" => "YouTube hiện không dịch được phụ đề nên đây là phụ đề gốc",
        "Sign in through your browser so videos you watch here show in your YouTube history and resume on your phone. It also plays age-restricted videos and ones YouTube shows a bot check for" => "Đăng nhập qua trình duyệt để video xem ở đây hiện trong nhật ký YouTube và xem tiếp được trên điện thoại. Nhờ vậy cũng phát được video giới hạn độ tuổi và video bị YouTube kiểm tra bot",
        _ => return None,
    })
}

struct Catalog {
    source: &'static str,
    messages: OnceLock<HashMap<String, String>>,
}

impl Catalog {
    const fn new(source: &'static str) -> Self {
        Self {
            source,
            messages: OnceLock::new(),
        }
    }

    fn messages(&self) -> &HashMap<String, String> {
        self.messages.get_or_init(|| {
            serde_json::from_str(self.source).expect("valid embedded interface catalog")
        })
    }
}

pub fn language() -> AppLanguage {
    crate::store::settings_snapshot().app_language
}

pub fn t(source: &str) -> &str {
    language().translate(source)
}

pub fn apply_component_locale() {
    gpui_kit::component::set_locale(language().code());
}

pub fn format(source: &str, args: &[&dyn Display]) -> String {
    format_template(t(source), args)
}

fn format_template(template: &str, args: &[&dyn Display]) -> String {
    let mut message = String::with_capacity(template.len());
    let mut rest = template;
    while let Some((prefix, field_and_tail)) = rest.split_once('{') {
        let Some((field, tail)) = field_and_tail.split_once('}') else {
            break;
        };
        message.push_str(prefix);
        if let Some(value) = field
            .parse::<usize>()
            .ok()
            .and_then(|index| args.get(index))
        {
            write!(message, "{value}").expect("writing to a string");
        } else {
            message.push('{');
            message.push_str(field);
            message.push('}');
        }
        rest = tail;
    }
    message.push_str(rest);
    message
}

// Catalogs can reorder arguments. Apply Rust's numeric formats at the call site.
macro_rules! tf {
    ($source:expr $(, $arg:expr)* $(,)?) => {
        $crate::i18n::format($source, &[$(&($arg) as &dyn std::fmt::Display),*])
    };
}

pub(crate) use tf;

#[cfg(test)]
mod tests {
    use super::{AppLanguage, format_template};
    use crate::store::Settings;

    #[test]
    fn old_settings_keep_the_interface_in_english() {
        let settings: Settings = serde_json::from_str(r#"{"language":"ru"}"#).unwrap();
        assert_eq!(settings.app_language, AppLanguage::English);
        assert_eq!(settings.language, "ru");
    }

    #[test]
    fn russian_interface_round_trips_independently() {
        let settings: Settings =
            serde_json::from_str(r#"{"app_language":"ru","language":"en"}"#).unwrap();
        assert_eq!(settings.app_language, AppLanguage::Russian);
        assert_eq!(settings.language, "en");
        assert_eq!(
            serde_json::to_value(settings).unwrap()["app_language"],
            "ru"
        );
    }

    #[test]
    fn extra_vietnamese_fills_what_the_catalog_leaves_in_english() {
        let vi = AppLanguage::Vietnamese;
        assert_eq!(vi.translate("Always show tab bar"), "Luôn hiện thanh thẻ");
        assert_eq!(vi.translate("New tab"), "Thẻ mới");
        let placeholders = |text: &str| text.matches('{').count();
        for (source, _) in vi.catalog().unwrap().messages() {
            assert_eq!(placeholders(source), placeholders(vi.translate(source)), "{source}");
        }
    }

    #[test]
    fn falls_back_to_the_source_text() {
        assert_eq!(AppLanguage::English.translate("Settings"), "Settings");
        assert_eq!(AppLanguage::Russian.translate("Settings"), "Настройки");
        assert_eq!(
            AppLanguage::Russian.translate("An untranslated label"),
            "An untranslated label"
        );
    }

    #[test]
    fn every_language_has_the_same_messages_and_arguments() {
        let reference = AppLanguage::Russian.catalog().unwrap().messages();
        let placeholders = |text: &str| {
            let mut slots: Vec<_> = text
                .split('{')
                .skip(1)
                .filter_map(|part| part.split_once('}'))
                .filter_map(|(field, _)| field.parse::<usize>().ok())
                .collect();
            slots.sort_unstable();
            slots
        };
        for &(language, _) in AppLanguage::OPTIONS {
            let saved = serde_json::to_value(language).unwrap();
            assert_eq!(saved, language.code());
            assert_eq!(
                serde_json::from_value::<AppLanguage>(saved).unwrap(),
                language
            );
            let Some(catalog) = language.catalog() else {
                continue;
            };
            let messages = catalog.messages();
            assert_eq!(messages.len(), reference.len(), "{}", language.code());
            for source in reference.keys() {
                let translated = &messages[source];
                assert!(
                    !translated.trim().is_empty(),
                    "{}: {source}",
                    language.code()
                );
                assert_eq!(
                    placeholders(translated),
                    placeholders(source),
                    "{}: {source}",
                    language.code()
                );
            }
        }
    }

    #[test]
    fn formatting_can_reorder_arguments_without_interpreting_inserted_text() {
        assert_eq!(
            format_template("{1} / {0}", &[&"title {1}", &42]),
            "42 / title {1}"
        );
        assert_eq!(
            format_template("{0}%", &[&format_args!("{:.1}", 1.24)]),
            "1.2%"
        );
    }

    #[test]
    fn arabic_interface_round_trips_and_translates() {
        let settings: Settings =
            serde_json::from_str(r#"{"app_language":"ar","language":"en"}"#).unwrap();
        assert_eq!(settings.app_language, AppLanguage::Arabic);
        assert_eq!(
            serde_json::to_value(settings).unwrap()["app_language"],
            "ar"
        );
        assert_eq!(AppLanguage::Arabic.translate("Settings"), "الإعدادات");
        assert_eq!(AppLanguage::Arabic.translate("Home"), "الصفحة الرئيسية");
        assert_eq!(AppLanguage::Arabic.translate("Subscribe"), "اشتراك");
    }

    #[test]
    fn portuguese_brazil_interface_round_trips_and_translates() {
        let settings: Settings =
            serde_json::from_str(r#"{"app_language":"pt","language":"en"}"#).unwrap();
        assert_eq!(settings.app_language, AppLanguage::PortugueseBrazil);
        assert_eq!(serde_json::to_value(settings).unwrap()["app_language"], "pt");
        assert_eq!(AppLanguage::PortugueseBrazil.translate("Settings"), "Configurações");
        assert_eq!(AppLanguage::PortugueseBrazil.translate("Home"), "Início");
        assert_eq!(AppLanguage::PortugueseBrazil.translate("Subscribe"), "Inscrever-se");
    }
}
