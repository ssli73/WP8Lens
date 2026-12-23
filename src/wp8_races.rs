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
        format!("{}・{}・{}・{}", surface_txt, dist_txt, self.age.label(), self.gender.label())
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
            fixed_race("皐月賞", "4月3週", 2000, TrackSurface::Turf, GenderLimit::Any, AgeLimit::Age3),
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
// Dream Match（ドリームマッチ）5 大場地分類
// ============================================================================
#[derive(Clone, Copy)]
pub struct DreamMatchCategory {
    pub name: &'static str,
    pub label_zh: &'static str,
    pub surface: TrackSurface,
    pub distances: &'static [u32],
    pub default_distances: &'static [u32],
    pub strategy_tip: &'static str,
}

impl DreamMatchCategory {
    pub fn range_label(&self, only_default: bool) -> String {
        let list = if only_default {
            self.default_distances
        } else {
            self.distances
        };
        let min_d = list.first().copied().unwrap_or(0);
        let max_d = list.last().copied().unwrap_or(0);
        if min_d == max_d {
            format!("{}{}m", self.surface.label(), min_d)
        } else {
            format!("{}{}~{}m", self.surface.label(), min_d, max_d)
        }
    }
}

pub const DREAM_MATCH_CATEGORIES: &[DreamMatchCategory] = &[
    DreamMatchCategory {
        name: "エクステンデット",
        label_zh: "長距離",
        surface: TrackSurface::Turf,
        distances: &[2500, 3000, 3200, 3400, 3600, 4000],
        default_distances: &[2500, 3000, 3200],
        strategy_tip: "Rank6必勝法：京都芝3000m(對手ヒシアマゾン) 或 中山芝2500m(對手Giant's Causeway)",
    },
    DreamMatchCategory {
        name: "クラシック",
        label_zh: "中距離",
        surface: TrackSurface::Turf,
        distances: &[2000, 2200, 2400],
        default_distances: &[2000, 2200, 2400],
        strategy_tip: "Rank6必勝法：東京芝2400m(對手Giant's Causeway)",
    },
    DreamMatchCategory {
        name: "マイル",
        label_zh: "一哩",
        surface: TrackSurface::Turf,
        distances: &[1600, 1800],
        default_distances: &[1600],
        strategy_tip: "Rank6必勝法：阪神芝1600m(對手Dayjur)",
    },
    DreamMatchCategory {
        name: "スプリント",
        label_zh: "短距離",
        surface: TrackSurface::Turf,
        distances: &[1000, 1200, 1300, 1400],
        default_distances: &[1200],
        strategy_tip: "Rank6必勝法：無距離陷阱（對手可選速度較低的 Machiavellian）",
    },
    DreamMatchCategory {
        name: "ダート",
        label_zh: "泥地",
        surface: TrackSurface::Dirt,
        distances: &[1200, 1600, 1800, 1900, 2000, 2100],
        default_distances: &[1200, 1600, 1800, 2000],
        strategy_tip: "Rank6必勝法：大井ダ2000m(對手Secret Circle)",
    },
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
pub fn matches_series(h: &HorseRow, series: &SeriesSpec, race_idx: Option<usize>, filter_gender: bool, filter_age: bool) -> bool {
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
        series.races.iter().all(|r| matches_race(h, r, filter_gender, filter_age))
    }
}

/// 判斷馬匹是否適合參加指定的 Dream Match 分類（或該分類中的特定距離）
pub fn matches_dream_match(
    h: &HorseRow,
    cat: &DreamMatchCategory,
    selected_dist: Option<u32>,
    only_default_courses: bool,
    allow_margin_200: bool,
) -> bool {
    if !surface_matches(h.abl.babatekisei, cat.surface) {
        return false;
    }
    let (d_min, d_max) = h.abl.distance_range();
    let eff_min = if allow_margin_200 { d_min.saturating_sub(200) } else { d_min };
    let eff_max = if allow_margin_200 { d_max + 200 } else { d_max };

    if let Some(dist) = selected_dist {
        dist >= eff_min && dist <= eff_max
    } else {
        let dists = if only_default_courses {
            cat.default_distances
        } else {
            cat.distances
        };
        dists.iter().any(|&d| d >= eff_min && d <= eff_max)
    }
}

/// 依指定 Dream Match 分類與距離組裝賽事規格（供預估勝率比對用）
pub fn dream_match_race_spec(cat: &DreamMatchCategory, dist: u32) -> RaceSpec {
    RaceSpec {
        name: cat.name,
        week: "12月4週",
        min_dist: dist,
        max_dist: dist,
        surface: cat.surface,
        gender: GenderLimit::Any,
        age: AgeLimit::Age3Plus,
        is_random_range: false,
    }
}

// ============================================================================
// 賽程預估勝率計算（與所有符合資格的現役電腦馬比對）
// ============================================================================

#[derive(Clone)]
pub struct CpuRivalSummary {
    pub id: u32,
    pub name: String,
    pub speed: u32,
    pub power: f64,
}

#[derive(Clone)]
pub struct RaceCpuPool {
    pub race_name: &'static str,
    pub race: RaceSpec,
    pub host_area: Option<usize>,
    pub total_cpu_count: usize,
    pub all_cpu_powers_desc: Vec<f64>,
    pub top_rivals: Vec<CpuRivalSummary>,
}

#[derive(Clone)]
pub struct HorseWinEstimate {
    pub win_rate: f64,
    pub sweep_rate: Option<f64>,
    pub avg_power: f64,
    pub rank_vs_cpu: usize,
    pub total_cpu: usize,
    pub per_race: Vec<(&'static str, f64)>,
    pub top3_rivals: Vec<(String, u32, f64)>,
}

/// 判斷系列賽的主辦地區（None 代表國際賽事，電腦對手涵蓋日／美／歐全球）
pub fn series_host_area(series: &SeriesSpec) -> Option<usize> {
    match series.group {
        SeriesGroup::Japan => Some(0),
        SeriesGroup::Usa => Some(1),
        SeriesGroup::Europe => Some(2),
        SeriesGroup::Series => match series.name {
            "サマー2000" | "サマースプリント" | "サマーマイル" => Some(0),
            _ => None,
        },
    }
}

/// 計算馬匹在指定賽事的綜合戰力分
pub fn calc_race_power(h: &HorseRow, race: &RaceSpec, host_area: Option<usize>) -> f64 {
    // 現役馬依目前成長度微調；幼駒／種馬分頁則以滿成長 100 估算巔峰戰力
    let growth_factor = if h.category == HorseCategory::Race {
        let g = h.growth_prog.min(100) as f64 / 100.0;
        0.78 + 0.22 * g
    } else {
        1.0
    };
    let sp_score = (h.abl.speed as f64) * growth_factor * 1.50;

    let sub_score = (h.abl.power as f64) * 0.55
        + (h.abl.syunpatsu as f64) * 0.55
        + (h.abl.konzyou as f64) * 0.55
        + (h.abl.seishin as f64) * 0.35
        + (h.abl.kashikosa as f64) * 0.30
        + (h.abl.zyuunan as f64) * 0.25
        + (h.abl.health as f64) * 0.15;

    // 距離適性扣分（落於最適距離外時每 100m 扣 3.5 分）
    let dist_penalty = if race.min_dist == 0 && race.max_dist == 0 {
        0.0
    } else {
        let (d_min, d_max) = h.abl.distance_range();
        let gap = if race.is_random_range {
            if d_max < race.min_dist {
                race.min_dist - d_max
            } else if d_min > race.max_dist {
                d_min - race.max_dist
            } else {
                0
            }
        } else {
            let low_gap = d_min.saturating_sub(race.min_dist);
            let high_gap = race.max_dist.saturating_sub(d_max);
            low_gap.max(high_gap)
        };
        (gap as f64 / 100.0) * 3.5
    };

    // 萬能○（2）在泥地略弱於純泥地（1）或萬能（3）
    let surface_penalty = if race.surface == TrackSurface::Dirt && h.abl.babatekisei == 2 {
        1.5
    } else {
        0.0
    };

    let mask = h.abl.tokusei_mask;
    let has_trait = |bit: u32| ((mask >> bit) & 1) != 0;
    let mut trait_bonus = 0.0;

    if has_trait(0) {
        trait_bonus += 2.0; // 大舞台
    }
    if has_trait(5) && race.max_dist >= 2800 {
        trait_bonus += 2.0; // 超長距離
    }
    if has_trait(8) && h.gender_zh == "牝" && race.gender == GenderLimit::Any {
        trait_bonus += 1.5; // 巾幗不讓鬚眉
    }
    if race.min_dist > 0 && race.min_dist == race.max_dist {
        if has_trait(18) && race.min_dist % 400 == 0 {
            trait_bonus += 1.0; // 根幹距離
        }
        if has_trait(19) && race.min_dist % 400 != 0 {
            trait_bonus += 1.0; // 非根幹距離
        }
    }
    if has_trait(21) && h.abl.senpou <= 1 {
        trait_bonus += 1.0; // 高速領放
    }
    if has_trait(22) && h.abl.senpou >= 3 {
        trait_bonus += 1.2; // 直路爆發
    }
    if has_trait(23) {
        trait_bonus += 0.8; // 狀態精調
    }

    if host_area.is_some_and(|ha| ha != h.area) {
        if has_trait(7) {
            trait_bonus += 1.5; // 海外遠征
        } else {
            let spirit_relief = (h.abl.seishin as f64 / 15.0) * 1.0;
            trait_bonus -= (1.8 - spirit_relief).max(0.3);
        }
    }

    sp_score + sub_score - dist_penalty - surface_penalty + trait_bonus
}

/// 針對單一賽事彙整所有符合資格的現役電腦馬戰力池
pub fn build_race_cpu_pool(
    race_horses: &[HorseRow],
    race: &RaceSpec,
    host_area: Option<usize>,
    cpu_area_filter: Option<usize>,
    filter_gender: bool,
    filter_age: bool,
) -> RaceCpuPool {
    let mut cpu_entries: Vec<CpuRivalSummary> = race_horses
        .iter()
        .filter(|h| {
            !h.is_retired
                && !h.is_player_owned
                && cpu_area_filter.map_or(true, |a| h.area == a)
                && matches_race(h, race, filter_gender, filter_age)
        })
        .map(|h| CpuRivalSummary {
            id: h.id,
            name: h.name.clone(),
            speed: h.abl.speed,
            power: calc_race_power(h, race, host_area),
        })
        .collect();

    cpu_entries.sort_by(|a, b| b.power.total_cmp(&a.power));

    let total_cpu_count = cpu_entries.len();
    let all_cpu_powers_desc: Vec<f64> = cpu_entries.iter().map(|e| e.power).collect();
    // 保留前 16 強（若檢視對象本身為電腦馬，排除自己後仍可湊滿 15 頭對手）
    cpu_entries.truncate(16);

    RaceCpuPool {
        race_name: race.name,
        race: *race,
        host_area,
        total_cpu_count,
        all_cpu_powers_desc,
        top_rivals: cpu_entries,
    }
}

fn single_race_win_prob(h: &HorseRow, pool: &RaceCpuPool) -> (f64, f64, usize) {
    const TAU: f64 = 4.0;
    const MAX_RIVALS: usize = 15;

    let my_power = calc_race_power(h, &pool.race, pool.host_area);
    let exclude_self_id = if !h.is_player_owned && h.category == HorseCategory::Race {
        Some(h.id)
    } else {
        None
    };

    let rivals: Vec<f64> = pool
        .top_rivals
        .iter()
        .filter(|r| exclude_self_id != Some(r.id))
        .take(MAX_RIVALS)
        .map(|r| r.power)
        .collect();

    let rank = pool.all_cpu_powers_desc.partition_point(|&p| p > my_power) + 1;

    if rivals.is_empty() {
        return (99.9, my_power, 1);
    }

    let max_p = rivals.iter().copied().fold(my_power, f64::max);
    let my_w = ((my_power - max_p) / TAU).exp();
    let total_w = my_w + rivals.iter().map(|&rp| ((rp - max_p) / TAU).exp()).sum::<f64>();

    let pct = ((my_w / total_w) * 100.0).clamp(0.1, 99.9);
    (pct, my_power, rank)
}

/// 計算馬匹在單場賽道或系列全賽道中，對上所有符合資格電腦馬的預估勝率與對手明細
pub fn estimate_horse_win_rate(h: &HorseRow, pools: &[RaceCpuPool]) -> HorseWinEstimate {
    if pools.is_empty() {
        return HorseWinEstimate {
            win_rate: 0.0,
            sweep_rate: None,
            avg_power: 0.0,
            rank_vs_cpu: 0,
            total_cpu: 0,
            per_race: Vec::new(),
            top3_rivals: Vec::new(),
        };
    }

    let mut per_race = Vec::with_capacity(pools.len());
    let mut sum_rate = 0.0;
    let mut prod_prob = 1.0;
    let mut sum_power = 0.0;
    let mut sum_rank = 0usize;
    let mut max_cpu = 0usize;

    let mut strongest_pool_idx = 0usize;
    let mut strongest_top_power = f64::NEG_INFINITY;

    for (idx, pool) in pools.iter().enumerate() {
        let (rate, power, rank) = single_race_win_prob(h, pool);
        per_race.push((pool.race_name, rate));
        sum_rate += rate;
        prod_prob *= rate / 100.0;
        sum_power += power;
        sum_rank += rank;
        if pool.total_cpu_count > max_cpu {
            max_cpu = pool.total_cpu_count;
        }
        if let Some(top) = pool.top_rivals.first() {
            if top.power > strongest_top_power {
                strongest_top_power = top.power;
                strongest_pool_idx = idx;
            }
        }
    }

    let n = pools.len() as f64;
    let exclude_self_id = if !h.is_player_owned && h.category == HorseCategory::Race {
        Some(h.id)
    } else {
        None
    };
    let top3_rivals = pools[strongest_pool_idx]
        .top_rivals
        .iter()
        .filter(|r| exclude_self_id != Some(r.id))
        .take(3)
        .map(|r| (r.name.clone(), r.speed, r.power))
        .collect();

    HorseWinEstimate {
        win_rate: sum_rate / n,
        sweep_rate: if pools.len() > 1 {
            Some((prod_prob * 100.0).clamp(0.0, 99.9))
        } else {
            None
        },
        avg_power: sum_power / n,
        rank_vs_cpu: (sum_rank + pools.len() / 2) / pools.len(),
        total_cpu: max_cpu,
        per_race,
        top3_rivals,
    }
}
