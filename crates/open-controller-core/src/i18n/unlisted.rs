//! Hiding controllers from the first screen, kept together to make all three locales complete.
pub struct Text {
    /// On the eye of a controller's tile.
    pub hide: &'static str,
    /// On the closed eye of a hidden one.
    pub show: &'static str,
    /// The button that shows the hidden ones, with how many there are.
    pub hidden: &'static str,
}

pub const EN: Text = Text { hide: "Hide", show: "Show", hidden: "Hidden ({})" };

pub const PT: Text = Text { hide: "Ocultar", show: "Mostrar", hidden: "Ocultos ({})" };

pub const ZH: Text = Text { hide: "隐藏", show: "显示", hidden: "已隐藏 ({})" };

pub const RU: Text = Text { hide: "Скрыть", show: "Показать", hidden: "Скрытые ({})" };
