//! Text for switching profiles: from a controller's button, and Undo after deleting one.

pub struct Text {
    /// The button editor's tab for a button that switches profiles.
    pub tab: &'static str,
    pub next: &'static str,
    pub previous: &'static str,
    pub switch_desc: &'static str,
    pub deleted: &'static str,
}

pub const EN: Text = Text {
    tab: "Profile",
    next: "Next profile",
    previous: "Previous profile",
    switch_desc: "Switches profile, even in a game. Profiles where this button is free get it too, so you can switch back.",
    deleted: "Profile deleted.",
};

pub const PT: Text = Text {
    tab: "Perfil",
    next: "Próximo perfil",
    previous: "Perfil anterior",
    switch_desc: "Troca de perfil, até no meio do jogo. Os perfis em que este botão está livre ganham o mesmo, para dar para voltar.",
    deleted: "Perfil apagado.",
};

pub const ZH: Text = Text {
    tab: "配置方案",
    next: "下一个配置方案",
    previous: "上一个配置方案",
    switch_desc: "切换配置方案，游戏中也可以。此按键空闲的配置方案也会获得该设置，方便切回。",
    deleted: "配置方案已删除。",
};
