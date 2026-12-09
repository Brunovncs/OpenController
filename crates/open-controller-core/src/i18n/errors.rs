//! Why something failed, kept together to make all three locales complete. Most are clauses that
//! go into a sentence such as "Could not install: {}.", so they start in lower case and end
//! without a full stop.
pub struct Text {
    pub offline: &'static str,
    pub timeout: &'static str,
    pub rate_limited: &'static str,
    pub http: &'static str,
    pub integrity: &'static str,
    pub network: &'static str,
    pub changed: &'static str,
    pub installer_exit: &'static str,
    pub not_started: &'static str,
    pub unpack: &'static str,
    pub disk: &'static str,
    pub no_installer: &'static str,
    pub not_a_profile: &'static str,
    pub profile_unreadable: &'static str,
    pub file_unreadable: &'static str,
    /// A sentence of its own, on the home screen.
    pub crash_stopped: &'static str,
}

pub const EN: Text = Text {
    offline: "no internet connection",
    timeout: "the connection timed out",
    rate_limited: "too many requests for now, try again later",
    http: "the server answered with error {}",
    integrity: "the download does not match its checksum",
    network: "the connection failed",
    changed: "the installer changed before it could run",
    installer_exit: "the installer ended with code {}",
    not_started: "the installer did not start",
    unpack: "the download could not be unpacked",
    disk: "the file could not be saved",
    no_installer: "this release has no installer for this system",
    not_a_profile: "it is not a profile file",
    profile_unreadable: "this version cannot read its profile",
    file_unreadable: "the file could not be read",
    crash_stopped: "OpenController crashed several times in a few minutes, so it did not start again on its own. It is running again now.",
};

pub const PT: Text = Text {
    offline: "sem conexão com a internet",
    timeout: "a conexão demorou demais",
    rate_limited: "pedidos demais por agora, tente mais tarde",
    http: "o servidor respondeu com o erro {}",
    integrity: "o download não confere com a soma de verificação",
    network: "a conexão falhou",
    changed: "o instalador mudou antes de rodar",
    installer_exit: "o instalador terminou com o código {}",
    not_started: "o instalador não abriu",
    unpack: "não deu para descompactar o download",
    disk: "não deu para salvar o arquivo",
    no_installer: "esta versão não tem instalador para este sistema",
    not_a_profile: "não é um arquivo de perfil",
    profile_unreadable: "esta versão não consegue ler o perfil",
    file_unreadable: "não deu para ler o arquivo",
    crash_stopped: "O OpenController travou várias vezes em poucos minutos, então não abriu de novo sozinho. Ele está rodando outra vez agora.",
};

pub const ZH: Text = Text {
    offline: "没有网络连接",
    timeout: "连接超时",
    rate_limited: "请求过多，请稍后再试",
    http: "服务器返回错误 {}",
    integrity: "下载的文件与校验值不符",
    network: "连接失败",
    changed: "安装程序在运行前被更改",
    installer_exit: "安装程序以代码 {} 结束",
    not_started: "安装程序未能启动",
    unpack: "无法解压下载的文件",
    disk: "无法保存文件",
    no_installer: "此版本没有适用于本系统的安装程序",
    not_a_profile: "这不是配置文件",
    profile_unreadable: "此版本无法读取其中的配置",
    file_unreadable: "无法读取该文件",
    crash_stopped: "OpenController 在几分钟内多次崩溃，因此没有自动重新启动。现在它已重新运行。",
};
