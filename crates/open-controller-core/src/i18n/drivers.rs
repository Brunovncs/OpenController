//! The drivers' cards in Settings, kept together to make all three locales complete.
pub struct Text {
    /// A filter driver was uninstalled for a reinstall and stays loaded until Windows restarts.
    pub reinstall_restart: &'static str,
    /// Windows restarted since: the reinstall's second half is one click away.
    pub reinstall_finish: &'static str,
}

pub const EN: Text = Text {
    reinstall_restart: "Uninstalled. Restart Windows, then come back here to install it again.",
    reinstall_finish: "Windows restarted. Install it again to finish.",
};

pub const PT: Text = Text {
    reinstall_restart: "Desinstalado. Reinicie o Windows e volte aqui para instalar de novo.",
    reinstall_finish: "O Windows reiniciou. Instale de novo para concluir.",
};

pub const ZH: Text = Text {
    reinstall_restart: "已卸载。请重启 Windows，然后回到这里重新安装。",
    reinstall_finish: "Windows 已重启。请重新安装以完成。",
};

pub const RU: Text = Text {
    reinstall_restart: "Удалено. Перезагрузите Windows и вернитесь сюда, чтобы установить снова.",
    reinstall_finish: "Windows перезагружена. Установите снова для завершения.",
};
