//! Human-edited reading notes. Dates describe publication, not patch validity.
//! A reference can explain a trade-off but never authorizes a shop or board action.
use super::{list, s, V};

pub const SOURCE: &str = "运营参考";
pub struct Guide {
    pub author: &'static str,
    pub subject: &'static str,
    pub note: &'static str,
    pub date: &'static str,
    pub url: &'static str,
    pub signals: &'static [&'static str],
    pub units: &'static [(&'static str, &'static str)],
}
pub const GUIDES:&[Guide]=&[
    Guide{author:"小嗨",subject:"通用 · 过渡看质量",date:"2022-08-12",url:"https://www.taptap.cn/moment/307136219542717732",
        units:&[],signals:&["transition","merge","gear","deploy"],
        note:"前期先比较两星前排和拿装输出。能扛能打时，别只为多亮一个羁绊就把两星换成一星。"},
    Guide{author:"兔子解说",subject:"通用 · 同行先成型",date:"2024-03-01",url:"https://www.taptap.cn/moment/512882228145947663",
        units:&[],signals:&["contest"],
        note:"同行先追出三星时，若自己的两星主力和前排还能撑住，比较补副核、调站位和继续追三的收益。"},
    Guide{author:"兔子解说",subject:"通用 · 掉血后的提速",date:"2021-08-17",url:"https://www.taptap.cn/moment/176680624470360788",
        units:&[],signals:&["pressure","stabilize","chase"],
        note:"连败损失较大时要找能立即稳场的升级点。三费主力有人抢时，先补全队两星的风险通常更低。"},
    Guide{author:"浮生大魔王",subject:"通用 · 升级后还有多少钱",date:"2021-09-02",url:"https://www.taptap.cn/moment/182337546510929563",
        units:&[],signals:&["level","nine","four","save"],
        note:"比较升级后还能拿到的战力。升完没有钱搜、也没有可上的人，先把钱留在手里，给下一轮补强留余地。"},
    Guide{author:"金铲铲鱼饼",subject:"S19 · 海之歌双核",date:"2026-12-17",url:"https://www.taptap.cn/moment/882565426993694807",
        units:&[("2551","艾希"),("2555","俄洛伊"),("2567","萨勒芬妮"),("2564","雷克顿")],signals:&["stabilize","chase","contest","merge","roll"],
        note:"六人口先看艾希、俄洛伊和萨勒芬妮的两星进度。掉血快先补眼前战力，能稳住再慢追艾希和俄洛伊。19.2d 艾希削弱后重看同行。"},
    Guide{author:"金铲铲鱼饼",subject:"S19 · 五杀凯尔",date:"2026-12-03",url:"https://www.taptap.cn/moment/877590030682427051",
        units:&[("4558","凯尔"),("5557","莫德凯撒"),("4569","约里克"),("2557","卡尔萨斯")],signals:&["contest","level","four","roll"],
        note:"同行抢凯尔时，比较提前升八找牌的成本。无人争抢且场面稳就多攒一轮，九级再按剩余血量决定补质量还是升十。"},
    Guide{author:"金铲铲鱼饼",subject:"S19 · 五杀解锁",date:"2026-12-13",url:"https://www.taptap.cn/moment/881226153761702782",
        units:&[("4558","凯尔"),("5557","莫德凯撒"),("1551","纳尔"),("1558","奥拉夫")],signals:&["unlock","transition","gear"],
        note:"纳尔、奥拉夫等五杀牌的星级还关系到莫德凯撒解锁。输出装可先交卡尔萨斯，换凯尔时复核任务进度。"},
    Guide{author:"橙子",subject:"S19 · 爵士天使",date:"2026-12-11",url:"https://www.cd6.com/gl/171726.html",
        units:&[("4558","凯尔"),("4561","梅尔"),("4569","约里克"),("3554","巴德")],signals:&["unlock","level","roll","four","stabilize"],
        note:"七人口先检查凯尔的解锁条件。八人口看凯尔和约里克能否同时稳住前后排，补齐两星再扩爵士乐。"},
    Guide{author:"金铲铲鱼饼",subject:"S19 · 爵士金克丝",date:"2026-12-05",url:"https://www.taptap.cn/moment/878361732945284174",
        units:&[("4557","金克丝"),("4562","希瓦娜"),("4561","梅尔"),("2558","卢锡安")],signals:&["contest","transition","four","level","roll"],
        note:"芸阿娜可暂带输出装。同行多时评估提前找牌，金克丝和希瓦娜都到两星再考虑升九。"},
    Guide{author:"金铲铲鱼饼",subject:"S19 · 真实伤害",date:"2026-12-24",url:"https://www.taptap.cn/moment/885312692733084408",
        units:&[("4567","亚索"),("4568","永恩"),("3555","艾克"),("5551","阿卡丽·真实伤害")],signals:&["stabilize","pressure","level","roll","unlock"],
        note:"用真实伤害积累奖励时，容错见底就提前收。八级先看亚索、永恩和蕾欧娜的质量，前排薄时先补两星。"},
    Guide{author:"金铲铲鱼饼",subject:"S19 · 天才玛尔扎哈",date:"2026-12-06",url:"https://www.taptap.cn/moment/878791959219536400",
        units:&[("3560","玛尔扎哈"),("3552","布隆"),("7550","纳什男爵")],signals:&["chase","roll","unlock","level"],
        note:"七级看玛尔扎哈和布隆的追三进度。搜牌同时核对乐器和男爵任务，别只顾刷新错过任务条件。"},
    Guide{author:"可可糖",subject:"S19 · 国风九五",date:"2026-12-16",url:"https://club.honor.com/cn/thread-30563072-1-1.html",
        units:&[("4566","霞"),("4565","孙悟空"),("4559","蕾欧娜"),("5555","李青")],signals:&["nine","level","roll","unlock","gear"],
        note:"霞先上场接装，八级看孙悟空是否解锁和蕾欧娜能否扛住，再分配肉装。升九后按解锁与来牌补高费。"},
    Guide{author:"金铲铲鱼饼",subject:"S19 · 编舞阿狸",date:"2026-12-04",url:"https://www.taptap.cn/moment/877974989351945428",
        units:&[("4550","阿狸"),("4554","盖伦"),("4561","梅尔"),("3557","加里奥")],signals:&["contest","transition","level","four","roll"],
        note:"法装可由卡尔萨斯过渡。阿狸有同行时评估提前升八的成本，先看能否拿到两星阿狸。"},
];

impl Guide {
    pub fn fits(&self, lib: &V, c: &V) -> bool {
        self.units.is_empty()
            || c["compId"] != "imported"
                && lib["set"] == 19
                && lib["version"] == "19.2d"
                && self.units.iter().all(|&(id, name)| {
                    list(&c["heroes"]).iter().any(|h| {
                        h["heroId"] == id
                            && h["heroName"] == name
                            && h["heroType"].as_u64().unwrap_or(0) == 0
                    }) && list(&lib["heroes"])
                        .iter()
                        .any(|h| h["id"] == id && h["name"] == name)
                })
    }
    pub fn title(&self) -> String {
        format!("{} · {}", self.author, self.subject)
    }
}
pub fn select(lib: &V, c: &V, signals: &[String]) -> Option<V> {
    let g = GUIDES
        .iter()
        .filter(|g| g.fits(lib, c))
        .filter_map(|g| {
            let i = signals
                .iter()
                .take(3)
                .position(|k| g.signals.contains(&k.as_str()))?;
            Some(((g.units.is_empty(), i), g))
        })
        .min_by_key(|(rank, _)| *rank)?
        .1;
    Some(serde_json::json!({"出处":g.title(),"日期":g.date,"参考":g.note}))
}
pub fn attach(row: &mut V) {
    if row["source"] == SOURCE {
        if let Some(g) = GUIDES.iter().find(|g| g.url == s(&row["url"])) {
            row["signals"] = serde_json::json!(g.signals);
        }
    }
}

#[test]
fn patch_competition_and_names_control_references() {
    use serde_json::json;
    let mut lib = json!({"set":19,"version":"19.2d","heroes":[]});
    let guide = GUIDES
        .iter()
        .find(|g| g.subject.contains("五杀凯尔"))
        .unwrap();
    lib["heroes"] = V::Array(
        guide
            .units
            .iter()
            .map(|(id, name)| json!({"id":id,"name":name}))
            .collect(),
    );
    let mut c = json!({"name":"任意名称","heroes":guide.units.iter().map(|(id,name)|json!({"heroId":id,"heroName":name})).collect::<Vec<_>>()});
    let pick = |db: &V, c: &V| {
        select(db, c, &["contest".into()]).unwrap()["出处"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(pick(&lib, &c).contains("五杀凯尔"));
    c["heroes"][0]["heroType"] = json!(1);
    assert!(pick(&lib, &c).contains("通用"));
    c["heroes"][0]["heroType"] = json!(0);
    lib["version"] = json!("19.3");
    assert!(pick(&lib, &c).contains("通用"));
    lib["version"] = json!("19.2d");
    lib["heroes"][0]["name"] = json!("同名异形");
    assert!(pick(&lib, &c).contains("通用"));
    assert!(select(&lib, &c, &["NEVER_SEND".into()]).is_none());
    for g in GUIDES {
        assert!(super::reference_allowed(g.url));
        assert!(!super::reference_allowed(&format!("{}#changed", g.url)));
    }
}
