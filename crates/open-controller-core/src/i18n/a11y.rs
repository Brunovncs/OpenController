//! Names screen readers say for the controls that show only an icon or a drawing.
pub struct Text {
    pub home: &'static str,
    pub back: &'static str,
    pub rename_profile: &'static str,
    pub delete_profile: &'static str,
    pub remove_program: &'static str,
    pub dismiss: &'static str,
    pub minimize: &'static str,
    pub maximize: &'static str,
    pub restore: &'static str,
    pub close: &'static str,
}

pub const EN: Text = Text {
    home: "Home",
    back: "Back",
    rename_profile: "Rename profile",
    delete_profile: "Delete profile",
    remove_program: "Remove program",
    dismiss: "Dismiss",
    minimize: "Minimize",
    maximize: "Maximize",
    restore: "Restore",
    close: "Close",
};

pub const PT: Text = Text {
    home: "Início",
    back: "Voltar",
    rename_profile: "Renomear perfil",
    delete_profile: "Excluir perfil",
    remove_program: "Remover programa",
    dismiss: "Dispensar",
    minimize: "Minimizar",
    maximize: "Maximizar",
    restore: "Restaurar",
    close: "Fechar",
};

pub const ZH: Text = Text {
    home: "主页",
    back: "返回",
    rename_profile: "重命名配置方案",
    delete_profile: "删除配置方案",
    remove_program: "移除应用",
    dismiss: "关闭提示",
    minimize: "最小化",
    maximize: "最大化",
    restore: "还原",
    close: "关闭",
};

pub const RU: Text = Text {
    home: "Главная",
    back: "Назад",
    rename_profile: "Переименовать профиль",
    delete_profile: "Удалить профиль",
    remove_program: "Удалить программу",
    dismiss: "Закрыть",
    minimize: "Свернуть",
    maximize: "Развернуть",
    restore: "Восстановить",
    close: "Закрыть",
};
