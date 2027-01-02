//! What the first screen says while no controller is connected: how to connect one, and where to
//! look when it does not show up.
pub struct Text {
    pub title: &'static str,
    pub body: &'static str,
    pub cable_title: &'static str,
    pub cable_body: &'static str,
    pub bluetooth_title: &'static str,
    pub bluetooth_body: &'static str,
    /// The button that opens the system's Bluetooth page, where there is one.
    pub bluetooth_settings: &'static str,
    pub not_showing: &'static str,
    /// The button that opens `help_url`.
    pub help: &'static str,
    /// The website's page on a controller the computer does not see, in this language.
    pub help_url: &'static str,
    /// The button that opens `list_url`.
    pub list: &'static str,
    /// The website's list of controllers, in this language.
    pub list_url: &'static str,
}

pub const EN: Text = Text {
    title: "No controllers connected",
    body: "Connect a controller and it shows up here on its own.",
    cable_title: "Cable or receiver",
    cable_body: "Plug the controller, or its receiver, into a USB port.",
    bluetooth_title: "Bluetooth",
    bluetooth_body: "Put the controller in pairing mode and pair it with the computer.",
    bluetooth_settings: "Bluetooth settings",
    not_showing: "Not showing up?",
    help: "What to do",
    help_url: "https://opencontroller.com.br/help/controller-not-detected",
    list: "Supported controllers",
    list_url: "https://opencontroller.com.br/controllers",
};

pub const PT: Text = Text {
    title: "Nenhum controle conectado",
    body: "Conecte um controle e ele aparece aqui sozinho.",
    cable_title: "Cabo ou receptor",
    cable_body: "Ligue o controle, ou o receptor dele, numa porta USB.",
    bluetooth_title: "Bluetooth",
    bluetooth_body: "Coloque o controle em modo de pareamento e pareie com o computador.",
    bluetooth_settings: "Configurações de Bluetooth",
    not_showing: "Não aparece?",
    help: "O que fazer",
    help_url: "https://opencontroller.com.br/pt/help/controller-not-detected",
    list: "Controles compatíveis",
    list_url: "https://opencontroller.com.br/pt/controllers",
};

pub const ZH: Text = Text {
    title: "尚未连接手柄",
    body: "连接手柄后，它会自动显示在这里。",
    cable_title: "数据线或接收器",
    cable_body: "把手柄或它的接收器插到 USB 接口。",
    bluetooth_title: "蓝牙",
    bluetooth_body: "让手柄进入配对模式，然后与电脑配对。",
    bluetooth_settings: "蓝牙设置",
    not_showing: "没有显示？",
    help: "解决办法",
    help_url: "https://opencontroller.com.br/zh/help/controller-not-detected",
    list: "支持的手柄",
    list_url: "https://opencontroller.com.br/zh/controllers",
};

pub const RU: Text = Text {
    title: "Нет подключённых геймпадов",
    body: "Подключите геймпад, и он появится здесь автоматически.",
    cable_title: "Кабель или ресивер",
    cable_body: "Подключите геймпад или его USB-адаптер в порт USB.",
    bluetooth_title: "Bluetooth",
    bluetooth_body: "Переведите геймпад в режим сопряжения и подключите к компьютеру.",
    bluetooth_settings: "Настройки Bluetooth",
    not_showing: "Не отображается?",
    help: "Что делать",
    help_url: "https://opencontroller.com.br",
    list: "Поддерживаемые геймпады",
    list_url: "https://opencontroller.com.br",
};
