//! The player numbers on a controller's tile, kept together to make all three locales complete.
pub struct Text {
    /// On a number another controller holds: clicking it trades players with that one.
    pub swap_with: &'static str,
    /// On an Xbox controller Windows hands to games itself, whose number cannot change here.
    pub fixed: &'static str,
}

pub const EN: Text =
    Text { swap_with: "Swap players with {}", fixed: "Windows numbers this controller itself, so its player can't be swapped." };

pub const PT: Text = Text {
    swap_with: "Trocar de jogador com {}",
    fixed: "O Windows numera este controle sozinho, então o jogador dele não pode ser trocado.",
};

pub const ZH: Text =
    Text { swap_with: "与 {} 交换玩家", fixed: "这个手柄的玩家编号由 Windows 自己分配，无法交换。" };

pub const RU: Text = Text {
    swap_with: "Поменять игрока местами с {}",
    fixed: "Windows сама назначает номер этому геймпаду, поэтому его слот нельзя поменять.",
};
