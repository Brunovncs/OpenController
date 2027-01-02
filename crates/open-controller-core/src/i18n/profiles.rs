//! Text for switching profiles: from a controller's button, and Undo after deleting one.

pub struct Text {
    /// The button editor's tab for a button that switches profiles.
    pub tab: &'static str,
    pub next: &'static str,
    pub previous: &'static str,
    pub switch_desc: &'static str,
    pub deleted: &'static str,
    /// Adds a program to the profile from its file, without it running.
    pub choose_file: &'static str,
    /// A file picked on Windows that is not a program.
    pub not_a_program: &'static str,
    /// A program given to this profile that another one had: its name, then that profile's.
    pub program_moved: &'static str,
    /// The switch that keeps the controller native while the profile is in use.
    pub native: &'static str,
    pub native_hint: &'static str,
    /// Under Native mode while a profile with native mode, not the switch, keeps it native.
    pub native_now: &'static str,
}

pub const EN: Text = Text {
    tab: "Profile",
    next: "Next profile",
    previous: "Previous profile",
    switch_desc: "Switches profile, even in a game. Profiles where this button is free get it too, so you can switch back.",
    deleted: "Profile deleted.",
    choose_file: "Choose a file…",
    program_moved: "{} switched on {} before. Now it switches on this profile.",
    not_a_program: "That is not a program. Pick the game's .exe file: shortcuts from Steam and other launchers do not work.",
    native: "Native mode with this profile",
    native_hint: "Games get the controller as it is, not as an Xbox controller, while this profile is in use or one of its programs above is open. For games that know it: it switches as the game starts.",
    native_now: "On now because of a profile with native mode.",
};

pub const PT: Text = Text {
    tab: "Perfil",
    next: "Próximo perfil",
    previous: "Perfil anterior",
    switch_desc: "Troca de perfil, até no meio do jogo. Os perfis em que este botão está livre ganham o mesmo, para dar para voltar.",
    deleted: "Perfil apagado.",
    choose_file: "Escolher arquivo…",
    program_moved: "{} ligava {} antes. Agora liga este perfil.",
    not_a_program: "Isso não é um programa. Escolha o arquivo .exe do jogo: atalhos da Steam e de outros launchers não servem.",
    native: "Modo nativo neste perfil",
    native_hint: "Os jogos recebem o controle como ele é, sem virar controle de Xbox, enquanto este perfil estiver em uso ou um dos programas acima estiver aberto. Para jogos que já conhecem o controle: a troca acontece quando o jogo abre.",
    native_now: "Ligado agora por causa de um perfil com modo nativo.",
};

pub const ZH: Text = Text {
    tab: "配置方案",
    next: "下一个配置方案",
    previous: "上一个配置方案",
    switch_desc: "切换配置方案，游戏中也可以。此按键空闲的配置方案也会获得该设置，方便切回。",
    deleted: "配置方案已删除。",
    choose_file: "选择文件…",
    program_moved: "{} 之前切换到 {}，现在切换到此配置方案。",
    not_a_program: "这不是程序。请选择游戏的 .exe 文件：Steam 和其他启动器的快捷方式无效。",
    native: "此配置方案使用原生模式",
    native_hint: "使用此配置方案时，或上方的某个程序打开时，游戏直接获得控制器本身，而不是 Xbox 控制器。适用于已支持该控制器的游戏：游戏启动时即切换。",
    native_now: "当前因某个启用原生模式的配置方案而开启。",
};

pub const RU: Text = Text {
    tab: "Профиль",
    next: "Следующий профиль",
    previous: "Предыдущий профиль",
    switch_desc: "Переключает профиль прямо во время игры. В профилях, где эта кнопка свободна, назначается то же действие, чтобы можно было вернуться.",
    deleted: "Профиль удалён.",
    choose_file: "Выбрать файл…",
    program_moved: "Файл {} раньше включал {}. Теперь он включает этот профиль.",
    not_a_program: "Это не программа. Выберите .exe-файл игры: ярлыки из Steam и других лаунчеров не подходят.",
    native: "Нативный режим для этого профиля",
    native_hint: "Игры видят геймпад напрямую, а не как контроллер Xbox, пока активен этот профиль или запущена одна из указанных программ.",
    native_now: "Сейчас включено из-за профиля с нативным режимом.",
};
