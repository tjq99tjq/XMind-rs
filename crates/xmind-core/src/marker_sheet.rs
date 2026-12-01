//! XMind 8 Update 9 的标记面板数据（取自官方 markerSheet.xml，图标已随包内嵌）。
//! 组名按 XMind 8 面板顺序与中文习惯命名。

pub struct Group {
    pub key: &'static str,
    pub name: &'static str,
    pub ids: &'static [&'static str],
}

pub static GROUPS: &[Group] = &[
    Group { key: "priorityMarkers", name: "优先级", ids: &[
        "priority-1", "priority-2", "priority-3", "priority-4", "priority-5", "priority-6", "priority-7", "priority-8", "priority-9"
    ] },
    Group { key: "smileyMarkers", name: "表情", ids: &[
        "smiley-smile", "smiley-laugh", "smiley-angry", "smiley-cry", "smiley-surprise", "smiley-boring", "smiley-embarrass"
    ] },
    Group { key: "taskMakers", name: "任务进度", ids: &[
        "task-start", "task-oct", "task-quarter", "task-3oct", "task-half", "task-5oct", "task-3quar", "task-7oct", "task-done", "task-pause"
    ] },
    Group { key: "flagMakers", name: "旗帜", ids: &[
        "flag-red", "flag-orange", "flag-yellow", "flag-blue", "flag-green", "flag-purple", "flag-gray", "flag-dark-green", "flag-dark-gray"
    ] },
    Group { key: "starMakers", name: "星标", ids: &[
        "star-red", "star-orange", "star-yellow", "star-blue", "star-green", "star-purple", "star-gray", "star-dark-green", "star-dark-gray"
    ] },
    Group { key: "peopleMakers", name: "人物", ids: &[
        "people-red", "people-orange", "people-yellow", "people-blue", "people-green", "people-purple", "people-gray", "people-dark-green", "people-dark-gray"
    ] },
    Group { key: "arrowMakers", name: "箭头", ids: &[
        "arrow-up", "arrow-up-right", "arrow-right", "arrow-down-right", "arrow-down", "arrow-down-left", "arrow-left", "arrow-up-left", "arrow-refresh"
    ] },
    Group { key: "symbolMakers", name: "符号", ids: &[
        "symbol-plus", "symbol-minus", "symbol-question", "symbol-exclam", "symbol-info", "symbol-attention", "symbol-wrong", "symbol-right", "symbol-pause", "c_simbol-plus", "c_simbol-minus", "c_simbol-question", "c_simbol-exclam", "c_simbol-info", "c_simbol-wrong", "c_simbol-right", "c_simbol-pause", "c_symbol_bar_chart", "c_symbol_contact", "c_symbol_dislike", "c_symbol_drink", "c_symbol_exercise", "c_symbol_flight", "c_symbol_heart", "c_symbol_like", "c_symbol_line_graph", "c_symbol_medals", "c_symbol_money", "c_symbol_music", "c_symbol_pen", "c_symbol_pie_chart", "c_symbol_shopping_cart", "c_symbol_telephone", "c_symbol_thermometer", "c_symbol_trophy"
    ] },
    Group { key: "monthMakers", name: "月份", ids: &[
        "month-jan", "month-feb", "month-mar", "month-apr", "month-may", "month-jun", "month-jul", "month-aug", "month-sep", "month-oct", "month-nov", "month-dec"
    ] },
    Group { key: "weekMakers", name: "星期", ids: &[
        "week-sun", "week-mon", "week-tue", "week-wed", "week-thu", "week-fri", "week-sat"
    ] },
    Group { key: "halfStarMarkers", name: "半星", ids: &[
        "half-star-green", "half-star-red", "half-star-yellow", "half-star-purple", "half-star-blue", "half-star-gray"
    ] },
    Group { key: "otherMarkers", name: "其他", ids: &[
        "other-calendar", "other-email", "other-phone", "other-phone2", "other-fax", "other-people", "other-people2", "other-clock", "other-coffee-cup", "other-question", "other-exclam", "other-lightbulb", "other-businesscard", "other-social", "other-chat", "other-note", "other-lock", "other-unlock", "other-yes", "other-no", "other-bomb"
    ] },
];

