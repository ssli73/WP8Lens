use crate::wp8_data::{HorseCategory, HorseRow};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TrackSurface {
    Turf, // 芝（僅草地 / 萬能）
    Dirt, // ダ（僅泥地 / 萬能）
    Any,  // 隨機賽事（芝或ダ皆有可能）
}

impl TrackSurface {
    pub fn label(self) -> &'static str {
        match self {
            Self::Turf => "芝",
            Self::Dirt => "ダ",
            Self::Any => "芝/ダ",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GenderLimit {
    Any,        // 公母皆可
    FemaleOnly, // 母馬限定
}

impl GenderLimit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "公母皆可",
            Self::FemaleOnly => "母馬限定",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AgeLimit {
    Age2,     // 2歲
    Age3,     // 3歲
    Age3Plus, // 3歲以上
}

impl AgeLimit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Age2 => "2歲",
            Self::Age3 => "3歲",
            Self::Age3Plus => "3歲以上",
        }
    }
}

#[derive(Clone, Copy)]
pub struct RaceSpec {
    pub name: &'static str,
    pub week: &'static str,
    pub min_dist: u32,
    pub max_dist: u32,
    pub surface: TrackSurface,
    pub gender: GenderLimit,
    pub age: AgeLimit,
    pub is_random_range: bool,
}

impl RaceSpec {
    pub fn dist_label(&self) -> String {
        if self.min_dist == 0 && self.max_dist == 0 {
            "隨機距離".to_string()
        } else if self.is_random_range && self.max_dist >= 4000 {
            format!("{}m以上", self.min_dist)
        } else if self.min_dist == self.max_dist {
            format!("{}m", self.min_dist)
        } else {
            format!("{}~{}m", self.min_dist, self.max_dist)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SeriesGroup {
    Japan,
    Usa,
    Europe,
    Series,
}

impl SeriesGroup {
    pub const ALL: [Self; 4] = [Self::Japan, Self::Usa, Self::Europe, Self::Series];

    pub fn label(self) -> &'static str {
        match self {
            Self::Japan => "日本",
            Self::Usa => "米国",
            Self::Europe => "欧州",
            Self::Series => "シリーズ",
        }
    }
}

pub struct SeriesSpec {
    pub group: SeriesGroup,
    pub name: &'static str,
    pub gender: GenderLimit,
    pub age: AgeLimit,
    pub races: &'static [RaceSpec],
}

impl SeriesSpec {
    pub fn summary_text(&self) -> String {
        let min_d = self
            .races
            .iter()
            .filter(|r| r.min_dist > 0)
            .map(|r| r.min_dist)
            .min()
            .unwrap_or(0);
        let max_d = self
            .races
            .iter()
            .filter(|r| r.max_dist > 0)
            .map(|r| r.max_dist)
            .max()
            .unwrap_or(0);

        let has_turf = self.races.iter().any(|r| r.surface == TrackSurface::Turf);
        let has_dirt = self.races.iter().any(|r| r.surface == TrackSurface::Dirt);
        let surface_txt = match (has_turf, has_dirt) {
            (true, true) => "芝＋ダ(全制霸需萬能)",
            (true, false) => "芝",
            (false, true) => "ダ",
            (false, false) => "芝/ダ",
        };
        let dist_txt = if min_d == max_d {
            format!("{}m", min_d)
        } else {
            format!("{}~{}m", min_d, max_d)
        };
        format!(
            "{}・{}・{}・{}",
            surface_txt,
            dist_txt,
            self.age.label(),
            self.gender.label()
        )
    }
}

const fn fixed_race(
    name: &'static str,
    week: &'static str,
    dist: u32,
    surface: TrackSurface,
    gender: GenderLimit,
    age: AgeLimit,
) -> RaceSpec {
    RaceSpec {
        name,
        week,
        min_dist: dist,
        max_dist: dist,
        surface,
        gender,
        age,
        is_random_range: false,
    }
}

const fn random_race(
    name: &'static str,
    week: &'static str,
    min_dist: u32,
    max_dist: u32,
    surface: TrackSurface,
    gender: GenderLimit,
    age: AgeLimit,
) -> RaceSpec {
    RaceSpec {
        name,
        week,
        min_dist,
        max_dist,
        surface,
        gender,
        age,
        is_random_range: true,
    }
}

// ============================================================================
// 3冠・シリーズ一覧（Winning Post 8 2018 全 23 項）
// ============================================================================
pub const SERIES_LIST: &[SeriesSpec] = &[
    // --- 日本 ---
    SeriesSpec {
        group: SeriesGroup::Japan,
        name: "牡馬3冠",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "皐月賞",
                "4月3週",
                2000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "日本ダービー",
                "5月5週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "菊花賞",
                "10月4週",
                3000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Japan,
        name: "牝馬3冠",
        gender: GenderLimit::FemaleOnly,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "桜花賞",
                "4月2週",
                1600,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "オークス",
                "5月4週",
                2400,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "秋華賞",
                "10月3週",
                2000,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Japan,
        name: "春古馬3冠",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3Plus,
        races: &[
            fixed_race(
                "大阪杯",
                "4月1週",
                2000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "天皇賞(春)",
                "5月1週",
                3200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "宝塚記念",
                "6月4週",
                2200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Japan,
        name: "秋古馬3冠",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3Plus,
        races: &[
            fixed_race(
                "天皇賞(秋)",
                "10月5週",
                2000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "ジャパンC",
                "11月4週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "有馬記念",
                "12月4週",
                2500,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    // --- 米国 ---
    SeriesSpec {
        group: SeriesGroup::Usa,
        name: "米国3冠",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "ケンタッキーダービー",
                "5月2週",
                2000,
                TrackSurface::Dirt,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "プリークネスS",
                "5月4週",
                1900,
                TrackSurface::Dirt,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "ベルモントS",
                "6月2週",
                2400,
                TrackSurface::Dirt,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Usa,
        name: "トリプルティアラ",
        gender: GenderLimit::FemaleOnly,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "エイコーンS",
                "6月1週",
                1600,
                TrackSurface::Dirt,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "CCAオークス",
                "7月4週",
                1800,
                TrackSurface::Dirt,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "アラバマS",
                "8月4週",
                2000,
                TrackSurface::Dirt,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
        ],
    },
    // --- 欧州 ---
    SeriesSpec {
        group: SeriesGroup::Europe,
        name: "欧州3牡マイル3冠",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "英/仏2000ギニー",
                "5月1~3週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "愛2000ギニー",
                "5月5週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "セントジェイムズパレスS",
                "6月4週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Europe,
        name: "欧州3牝マイル3冠",
        gender: GenderLimit::FemaleOnly,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "英/仏1000ギニー",
                "5月1~3週",
                1600,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "愛1000ギニー",
                "5月5週",
                1600,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "コロネーションS",
                "6月4週",
                1600,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Europe,
        name: "欧州3冠",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "英ダービー",
                "6月2週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "キングジョージ",
                "8月1週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "凱旋門賞",
                "10月2週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Europe,
        name: "欧州オークス3冠",
        gender: GenderLimit::FemaleOnly,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "英オークス",
                "6月2週",
                2400,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "愛オークス",
                "7月3週",
                2400,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "ヨークシャーオークス",
                "8月5週",
                2400,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Europe,
        name: "英国3冠",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "英2000ギニー",
                "5月1週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "英ダービー",
                "6月2週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "英セントレジャー",
                "9月2週",
                3000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Europe,
        name: "英国牝馬3冠",
        gender: GenderLimit::FemaleOnly,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "英1000ギニー",
                "5月1週",
                1600,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "英オークス",
                "6月2週",
                2400,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "英セントレジャー",
                "9月2週",
                3000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Europe,
        name: "仏国3冠",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "仏2000ギニー",
                "5月3週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "仏ダービー",
                "6月1週",
                2100,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "パリ大賞典",
                "7月3週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Europe,
        name: "仏国牝馬3冠",
        gender: GenderLimit::FemaleOnly,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "仏1000ギニー",
                "5月3週",
                1600,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "仏オークス",
                "6月3週",
                2100,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "ヴェルメイユ賞",
                "9月3週",
                2400,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Europe,
        name: "愛国3冠",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "愛2000ギニー",
                "5月5週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "愛ダービー",
                "7月1週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "愛セントレジャー",
                "9月3週",
                2800,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Europe,
        name: "愛国牝馬3冠",
        gender: GenderLimit::FemaleOnly,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "愛1000ギニー",
                "5月5週",
                1600,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "愛オークス",
                "7月3週",
                2400,
                TrackSurface::Turf,
                GenderLimit::FemaleOnly,
                AgeLimit::Age3,
            ),
            fixed_race(
                "愛セントレジャー",
                "9月3週",
                2800,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    // --- シリーズ ---
    SeriesSpec {
        group: SeriesGroup::Series,
        name: "アジアマイルCh",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3Plus,
        races: &[
            fixed_race(
                "フューチュリティS",
                "3月2週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "ドバイターフ",
                "3月5週",
                1800,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "チャンピオンズマイル",
                "4月4週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "安田記念",
                "6月1週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Series,
        name: "グローバルスプリントCh",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3Plus,
        races: &[
            fixed_race(
                "BCライトニング",
                "2月2週",
                1000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "高松宮記念",
                "3月5週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "アルクオーツSP",
                "3月5週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "チェアマンズSP",
                "4月4週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "キングズスタンドS",
                "6月3週",
                1000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "ダイヤモンドJS",
                "6月4週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "ジュライC",
                "7月2週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "スプリンターズS",
                "10月1週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "ダーレークラシック",
                "11月2週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "香港スプリント",
                "12月2週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Series,
        name: "サマー2000",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3Plus,
        races: &[
            fixed_race(
                "七夕賞",
                "7月2週",
                2000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "函館記念",
                "7月3週",
                2000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "小倉記念",
                "8月2週",
                2000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "札幌記念",
                "8月3週",
                2000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "新潟記念",
                "9月1週",
                2000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Series,
        name: "サマースプリント",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3Plus,
        races: &[
            fixed_race(
                "函館スプリントS",
                "6月3週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "CBC賞",
                "7月1週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "アイビスSD",
                "8月1週",
                1000,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "北九州記念",
                "8月4週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "キーンランドC",
                "8月5週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "セントウルS",
                "9月2週",
                1200,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Series,
        name: "サマーマイル",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3Plus,
        races: &[
            fixed_race(
                "中京記念",
                "7月4週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "関屋記念",
                "8月3週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
            fixed_race(
                "京成杯AH",
                "9月2週",
                1600,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3Plus,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Series,
        name: "5大ダービー",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "ケンタッキーダービー",
                "5月2週",
                2000,
                TrackSurface::Dirt,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "日本ダービー",
                "5月5週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "仏ダービー",
                "6月1週",
                2100,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "英ダービー",
                "6月2週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "愛ダービー",
                "7月1週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
        ],
    },
    SeriesSpec {
        group: SeriesGroup::Series,
        name: "7大ダービー",
        gender: GenderLimit::Any,
        age: AgeLimit::Age3,
        races: &[
            fixed_race(
                "UAEダービー",
                "3月5週",
                1900,
                TrackSurface::Dirt,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "ケンタッキーダービー",
                "5月2週",
                2000,
                TrackSurface::Dirt,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "日本ダービー",
                "5月5週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "仏ダービー",
                "6月1週",
                2100,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "英ダービー",
                "6月2週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "愛ダービー",
                "7月1週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
            fixed_race(
                "ドイツダービー",
                "7月2週",
                2400,
                TrackSurface::Turf,
                GenderLimit::Any,
                AgeLimit::Age3,
            ),
        ],
    },
];

// ============================================================================
// 世界頂上決戦（[欧州]：尾數 5 年 ／ [米国]：尾數 0 年）
// ============================================================================
pub const SUMMIT_EUROPE: &[RaceSpec] = &[
    fixed_race(
        "ケンタッキーダービー",
        "5月2週",
        2000,
        TrackSurface::Dirt,
        GenderLimit::Any,
        AgeLimit::Age3,
    ),
    fixed_race(
        "凱旋門賞",
        "10月2週",
        2400,
        TrackSurface::Turf,
        GenderLimit::Any,
        AgeLimit::Age3Plus,
    ),
    fixed_race(
        "ジャパンC",
        "11月4週",
        2400,
        TrackSurface::Turf,
        GenderLimit::Any,
        AgeLimit::Age3Plus,
    ),
    random_race(
        "2歳戦(隨機)",
        "隨機",
        0,
        0,
        TrackSurface::Any,
        GenderLimit::Any,
        AgeLimit::Age2,
    ),
    random_race(
        "短距離戦(隨機)",
        "隨機",
        1000,
        1700,
        TrackSurface::Any,
        GenderLimit::Any,
        AgeLimit::Age3Plus,
    ),
    random_race(
        "中距離戦(隨機)",
        "隨機",
        1800,
        2400,
        TrackSurface::Any,
        GenderLimit::Any,
        AgeLimit::Age3Plus,
    ),
    random_race(
        "長距離戦(隨機)",
        "隨機",
        2800,
        4000,
        TrackSurface::Any,
        GenderLimit::Any,
        AgeLimit::Age3Plus,
    ),
];

pub const SUMMIT_USA: &[RaceSpec] = &[
    fixed_race(
        "ケンタッキーダービー",
        "5月2週",
        2000,
        TrackSurface::Dirt,
        GenderLimit::Any,
        AgeLimit::Age3,
    ),
    fixed_race(
        "凱旋門賞",
        "10月2週",
        2400,
        TrackSurface::Turf,
        GenderLimit::Any,
        AgeLimit::Age3Plus,
    ),
    fixed_race(
        "ジャパンC",
        "11月4週",
        2400,
        TrackSurface::Turf,
        GenderLimit::Any,
        AgeLimit::Age3Plus,
    ),
    random_race(
        "2歳戦(隨機)",
        "隨機",
        0,
        0,
        TrackSurface::Any,
        GenderLimit::Any,
        AgeLimit::Age2,
    ),
    random_race(
        "短距離戦(隨機)",
        "隨機",
        1000,
        1700,
        TrackSurface::Any,
        GenderLimit::Any,
        AgeLimit::Age3Plus,
    ),
    random_race(
        "中距離戦(隨機)",
        "隨機",
        1800,
        2000,
        TrackSurface::Any,
        GenderLimit::Any,
        AgeLimit::Age3Plus,
    ),
    random_race(
        "牝馬限定(隨機)",
        "隨機",
        0,
        0,
        TrackSurface::Any,
        GenderLimit::FemaleOnly,
        AgeLimit::Age3Plus,
    ),
];

// ============================================================================
// 馬匹適性判斷邏輯（距離適性 ±200m + 場地性質 + 性別 + 年齡）
// ============================================================================

/// 0=草地(芝), 1=泥地(ダ), 2=萬能○, 3=萬能
pub fn surface_matches(babatekisei: u32, req: TrackSurface) -> bool {
    match req {
        TrackSurface::Turf => matches!(babatekisei, 0 | 2 | 3),
        TrackSurface::Dirt => matches!(babatekisei, 1 | 2 | 3),
        TrackSurface::Any => true,
    }
}

fn gender_matches(gender_zh: &str, req: GenderLimit) -> bool {
    match req {
        GenderLimit::Any => true,
        GenderLimit::FemaleOnly => gender_zh == "牝",
    }
}

fn age_matches(h: &HorseRow, req: AgeLimit) -> bool {
    // 僅對「現役馬」套用年齡限制，切到幼駒(0~1歲)或種馬分頁時不受年齡影響
    if h.category != HorseCategory::Race {
        return true;
    }
    match req {
        AgeLimit::Age2 => h.age == 2,
        AgeLimit::Age3 => h.age == 3,
        AgeLimit::Age3Plus => h.age >= 3,
    }
}

pub fn matches_race(h: &HorseRow, race: &RaceSpec, filter_gender: bool, filter_age: bool) -> bool {
    if !surface_matches(h.abl.babatekisei, race.surface) {
        return false;
    }
    if filter_gender && !gender_matches(h.gender_zh, race.gender) {
        return false;
    }
    if filter_age && !age_matches(h, race.age) {
        return false;
    }
    if race.min_dist == 0 && race.max_dist == 0 {
        return true;
    }

    let (d_min, d_max) = h.abl.distance_range();
    let eff_min = d_min.saturating_sub(200);
    let eff_max = d_max + 200;

    if race.is_random_range {
        eff_min <= race.max_dist && eff_max >= race.min_dist
    } else {
        race.min_dist >= eff_min && race.max_dist <= eff_max
    }
}

/// 判斷馬匹是否符合指定 3冠／系列（race_idx 為 None 時代表全賽道皆符合）
pub fn matches_series(
    h: &HorseRow,
    series: &SeriesSpec,
    race_idx: Option<usize>,
    filter_gender: bool,
    filter_age: bool,
) -> bool {
    if let Some(idx) = race_idx {
        series
            .races
            .get(idx)
            .is_some_and(|r| matches_race(h, r, filter_gender, filter_age))
    } else {
        if filter_gender && !gender_matches(h.gender_zh, series.gender) {
            return false;
        }
        if filter_age && !age_matches(h, series.age) {
            return false;
        }
        series
            .races
            .iter()
            .all(|r| matches_race(h, r, filter_gender, filter_age))
    }
}
