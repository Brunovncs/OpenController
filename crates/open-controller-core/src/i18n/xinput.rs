//! What the window says of a controller in XInput mode, which games read directly, kept together
//! to make all three locales complete.
pub struct Text {
    /// The chip on its tile.
    pub chip: &'static str,
    /// Behind its tile's chip and the line at the top of its page.
    pub notice: &'static str,
    /// That line.
    pub short: &'static str,
    /// The button that opens `help_url`.
    pub help: &'static str,
    /// The website's page on XInput mode, in this language.
    pub help_url: &'static str,
}

pub const EN: Text = Text {
    chip: "XInput mode",
    notice: "This controller is in XInput mode: Windows already hands it to games. To remap buttons, fix stick drift or tune the triggers, switch the controller to its D-input or Switch mode.",
    short: "XInput mode. To remap, switch it to D-input or Switch mode.",
    help: "Help",
    help_url: "https://opencontroller.com.br/help/xinput-mode",
};

pub const PT: Text = Text {
    chip: "Modo XInput",
    notice: "Este controle está em modo XInput: o Windows já o entrega aos jogos. Para remapear, corrigir drift ou usar gatilhos, troque o controle para o modo D-input ou Switch.",
    short: "Modo XInput. Para remapear, mude o controle para D-input ou Switch.",
    help: "Ajuda",
    help_url: "https://opencontroller.com.br/pt/help/xinput-mode",
};

pub const ZH: Text = Text {
    chip: "XInput 模式",
    notice: "这个手柄处于 XInput 模式：Windows 已经直接把它交给游戏。要重映射按键、修正摇杆漂移或调整扳机，请把手柄切换到 D-input 或 Switch 模式。",
    short: "XInput 模式。要重映射，请切换到 D-input 或 Switch 模式。",
    help: "帮助",
    help_url: "https://opencontroller.com.br/zh/help/xinput-mode",
};

pub const RU: Text = Text {
    chip: "Режим XInput",
    notice: "Геймпад работает в режиме XInput: Windows передаёт его играм напрямую. Чтобы переназначать кнопки, убрать дрифт стиков или настроить триггеры, переключите геймпад в режим D-input или Switch.",
    short: "Режим XInput. Для настройки переключите в режим D-input или Switch.",
    help: "Справка",
    help_url: "https://opencontroller.com.br",
};
