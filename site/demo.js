"use strict";

const $ = selector => document.querySelector(selector);

const teams = {
  APP: ["앱", "App"],
  WEB: ["웹", "Web"],
  DES: ["디자인", "Design"],
};
const states = [
  ["할 일", "Todo"], ["진행 중", "In progress"], ["검토 중", "In review"], ["완료", "Done"],
];
// Fictional snapshot. Day numbers are relative to December 1, including adjacent months.
const sample = [
  [-21, "APP-1", 3, "", "첫 화면", "Welcome screen"],
  [-15, "DES-2", 3, "Kai", "색상 가이드", "Color guide"],
  [-11, "WEB-3", 2, "", "도움말", "Help center"],
  [-4, "APP-4", 3, "", "알림 설정", "Notifications"],
  [1, "APP-8", 3, "", "탐색 메뉴", "Navigation"],
  [3, "APP-9", 3, "", "검색 결과", "Search results"],
  [3, "DES-7", 2, "", "요약 화면", "Overview"],
  [4, "WEB-9", 3, "Kai", "로그인", "Sign in"],
  [7, "WEB-12", 3, "", "가격표", "Pricing"],
  [9, "APP-10", 1, "", "로그인 오류", "Login error"],
  [10, "WEB-13", 2, "Bo", "통계 차트", "Charts"],
  [11, "DES-11", 2, "", "다크 모드", "Dark mode"],
  [14, "WEB-15", 1, "", "홈 개편", "Home page"],
  [15, "APP-12", 3, "", "권한 검토", "Permissions"],
  [17, "APP-14", 1, "", "알림 설정", "Alert settings"],
  [17, "WEB-16", 0, "", "도움말 번역", "Translate FAQ"],
  [18, "DES-13", 1, "Kai", "아이콘", "Icons"],
  [21, "APP-16", 0, "", "검색 필터", "Search filters"],
  [23, "WEB-17", 0, "", "내보내기", "Export"],
  [24, "APP-18", 0, "", "마감일 조회", "Due dates"],
  [24, "DES-19", 2, "", "월간 보기", "Month view"],
  [24, "WEB-20", 1, "", "키보드 탐색", "Keyboard navigation"],
  [24, "WEB-21", 0, "Bo", "빠른 검색", "Quick search"],
  [29, "WEB-23", 0, "", "시작 가이드", "Quick start"],
  [31, "APP-24", 0, "", "월간 리포트", "Report"],
  [35, "DES-25", 2, "", "배너", "Banner"],
  [42, "APP-26", 0, "", "새해 테마", "New theme"],
  [50, "WEB-27", 0, "Bo", "활동 기록", "Activity log"],
  [57, "WEB-28", 0, "", "계정 설정", "Account settings"],
  [null, "APP-28", 1, "", "초대 메일", "Invite email"],
  [null, "WEB-31", 1, "", "가이드 이미지 교체", "Update guide images"],
  [null, "DES-32", 0, "", "빈 화면 문구", "Empty state copy"],
  [null, "APP-33", 0, "", "알림 소리 추가", "Notification sound"],
  [null, "WEB-34", 1, "Kai", "검색 개선", "Improve search"],
  [2, "WEB-40", 3, "", "작업실 소개", "Studio intro", 1],
  [8, "DES-41", 1, "", "브랜드 컬러", "Brand colors", 1],
  [16, "DES-42", 2, "Bo", "스타일 가이드", "Style guide", 1],
  [21, "APP-43", 1, "", "전시 일정", "Exhibition", 1],
  [null, "DES-44", 2, "", "포스터 인쇄", "Print posters", 1],
  [null, "WEB-45", 0, "", "포트폴리오 공개", "Publish portfolio", 1],
].map(([day, id, state, owner, ko, en, space = 0]) => ({
  day, id, state, owner, space, title: [ko, en], team: id.split("-")[0],
}));

const calendar = $("#calendar");
const panel = $("aside");
const team = $("#team");
const space = $("#space");
let lang = new URLSearchParams(location.search).get("lang") === "en" ? 1 : 0;
let offset, issues, filters, selection, search, lastAssignment, dragging;
const t = (ko, en) => lang ? en : ko;
const date = day => new Date(2026, 11, day);
const format = (day, options) => date(day).toLocaleDateString(t("ko-KR", "en-US"), options);
const fullDate = day => format(day, { dateStyle: "full" });
const owner = issue => issue.owner || t("나", "Me");
const filter = () => filters[space.selectedIndex];
const visible = issue => issue.space === space.selectedIndex && (!filter().mine || !issue.owner)
  && (!filter().team || filter().team === issue.team);

function element(tag, text, className) {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  if (className) node.className = className;
  return node;
}

function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const use = document.createElementNS(svg.namespaceURI, "use");
  svg.setAttribute("aria-hidden", "true");
  use.setAttribute("href", "#" + name);
  svg.append(use);
  return svg;
}

function dot(issue) {
  return element("i", "", "state-" + issue.state);
}

function issueButton(issue, list) {
  const button = element("button", "", "issue");
  enableDrag(button, issue);
  button.append(dot(issue), element("small", issue.id), element("span", issue.title[lang]));
  if (list) button.append(icon("left"));
  button.title = [issue.id, issue.title[lang], states[issue.state][lang], owner(issue)].join(" · ");
  button.ariaLabel = fullDate(issue.day) + " " + button.title;
  button.onclick = () => openPanel(issue.day, issue, list ? selection.origin : button);
  return button;
}

function dueOn(day) {
  return issues.filter(issue => issue.day === day && visible(issue))
    .sort((a, b) => a.id.localeCompare(b.id, "en", {numeric: true}));
}

function dayCell(day, adjacent) {
  const rows = dueOn(day);
  const cell = element("div", "", adjacent ? "cell adjacent" : "cell");
  cell.dataset.day = day;
  const button = element("button", "", "date");
  const holiday = {25: t("성탄절", "Christmas"), 32: t("신정", "New Year’s Day")}[day];
  if (holiday || date(day).getDay() === 0) button.classList.add("red");
  button.append(element("span", String(date(day).getDate()), day === 19 ? "today" : ""));
  if (holiday) button.append(element("small", holiday));
  const dots = element("div", "", "dots");
  dots.append(...rows.slice(0, 3).map(dot));
  button.append(dots);
  button.title = holiday || fullDate(day);
  button.ariaLabel = [fullDate(day), holiday, rows.length + t("건", " due")].filter(Boolean).join(", ");
  button.onclick = () => openPanel(day, null, button);
  cell.append(button);
  cell.onclick = event => { if (event.target === cell) button.click(); };
  for (const issue of rows.slice(0, 2)) cell.append(issueButton(issue, false));
  if (rows.length > 2) {
    const more = element("button", "+" + (rows.length - 2) + t("개 더 보기", " more"), "more");
    more.onclick = () => openPanel(day, null, more);
    cell.append(more);
  }
  return cell;
}

function render() {
  const start = new Date(2026, 11 + offset, 1);
  const end = new Date(2026, 12 + offset, 0);
  const first = [-29, 1, 32][offset + 1];
  const last = first + end.getDate() - 1;
  $("#month").textContent = start.getFullYear() + ". " + String(start.getMonth() + 1).padStart(2, "0");
  $("#month").ariaLabel = format(first, {year: "numeric", month: "long"});
  $("#prev").disabled = offset === -1;
  $("#next").disabled = offset === 1;
  $("#mine").ariaPressed = String(filter().mine);
  $("#all").ariaPressed = String(!filter().mine);
  team.value = filter().team;
  calendar.replaceChildren();
  for (let i = 0; i < 7; i++) {
    calendar.append(element("div", format(6 + i, {weekday: "short"}), i ? "weekday" : "weekday red"));
  }
  for (let day = first - start.getDay(); day <= last + 6 - end.getDay(); day++) {
    calendar.append(dayCell(day, day < first || day > last));
  }
  renderPanel();
  renderNotice();
}

function openPanel(day, issue, origin) {
  selection = {day, issue, origin};
  renderPanel();
  $("#heading").focus({preventScroll: true});
  $("#heading").scrollIntoView({block: "nearest"});
}

function renderPanel() {
  $(".selected")?.classList.remove("selected");
  panel.hidden = !selection;
  if (!selection) {
    $("#content").replaceChildren();
    return;
  }
  const {day, issue} = selection;
  document.querySelector('[data-day="' + day + '"]').classList.add("selected");
  const content = $("#content");
  const heading = element("h3", issue ? issue.title[lang] : format(day, {month: "long", day: "numeric"}));
  heading.id = "heading";
  heading.tabIndex = -1;
  if (issue) {
    const back = element("button", issue.id, "back");
    back.prepend(icon("left"));
    back.ariaLabel = issue.id + " · " + t("날짜 목록", "Back to date");
    back.onclick = backToList;
    const details = element("dl");
    const status = element("select");
    status.ariaLabel = t("상태", "Status");
    for (const name of states) status.add(new Option(name[lang]));
    status.selectedIndex = issue.state;
    status.onchange = () => {
      issue.state = status.selectedIndex;
      render();
      $("dd select").focus();
    };
    for (const [name, value] of [
      [t("상태", "Status"), ""], [t("팀", "Team"), teams[issue.team][lang]],
      [t("담당자", "Assignee"), owner(issue)], [t("마감일", "Due date"), fullDate(day)],
    ]) {
      const field = element("dd", value);
      if (!value) field.append(dot(issue), status);
      details.append(element("dt", name), field);
    }
    content.replaceChildren(back, heading, details);
    return;
  }

  heading.append(element("small", format(day, {weekday: "long"})));
  const list = element("div", "", "due");
  const rows = dueOn(day);
  for (const row of rows) list.append(issueButton(row, true));
  if (!rows.length) list.append(element("p", t("이날 마감인 이슈가 없어요.", "No issues due.")));
  const title = element("h4", t("마감일 미지정", "No due date"));
  const input = element("input");
  input.type = "search";
  input.id = "search";
  input.placeholder = input.ariaLabel = t("이슈 검색", "Search issues");
  input.value = search;
  input.oninput = () => {
    search = input.value;
    renderUnscheduled();
  };
  const label = element("label", "", "search");
  label.append(icon("glass"), input);
  const drawer = element("div", "", "drawer");
  drawer.append(title, label, element("div", "", "results"));
  content.replaceChildren(heading, list, drawer);
  renderUnscheduled();
}

function renderUnscheduled() {
  const results = $(".results");
  results.replaceChildren();
  const all = issues.filter(row => row.day === null && visible(row));
  const title = $(".drawer h4");
  title.querySelector("small")?.remove();
  title.append(element("small", String(all.length)));
  for (const row of all) {
    const label = row.id + " · " + teams[row.team][lang];
    if (!(label + " " + row.title[lang]).toLowerCase().includes(search.trim().toLowerCase())) continue;
    const button = element("button", "", "undated");
    enableDrag(button, row);
    const summary = element("span", row.title[lang]);
    summary.append(element("small", label));
    button.append(element("b", "", "grip"), dot(row), summary, icon("plus"));
    button.ariaLabel = row.title[lang] + " " + label + t(" · 마감일 지정 ", " · Set due date ") + fullDate(selection.day);
    button.onclick = () => assign(row, selection.day);
    results.append(button);
  }
  if (!results.childElementCount) results.append(element("p", all.length
    ? t("검색 결과가 없어요.", "No matches.") : t("미지정 이슈가 없어요.", "All issues scheduled.")));
}

function enableDrag(button, issue) {
  button.dataset.issue = issue.id;
  button.draggable = true;
  button.ondragstart = event => {
    dragging = issue;
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", issue.id);
  };
}

function clearDrag() {
  dragging = null;
  $(".target")?.classList.remove("target");
}
// Touch browsers do not consistently support HTML drag events. Leave the
// unscheduled list scrollable except for its handle, and keep a tap on + intact.
const demo = $("#demo");
let touch;
function endTouch() {
  touch?.card?.remove();
  touch = null;
  clearDrag();
}
demo.addEventListener("pointerdown", event => {
  if (event.pointerType !== "touch" || !event.isPrimary) return;
  const button = event.target.closest(".issue, .undated");
  if (!button || (button.matches(".undated") && !event.target.closest(".grip"))) return;
  touch = {id: event.pointerId, x: event.clientX, y: event.clientY, button};
});
demo.addEventListener("pointermove", event => {
  if (touch?.id !== event.pointerId) return;
  const {clientX: x, clientY: y} = event;
  if (!touch.card) {
    if (Math.hypot(x - touch.x, y - touch.y) < 7) return;
    const row = issues.find(issue => issue.id === touch.button.dataset.issue);
    touch.button.setPointerCapture(event.pointerId);
    dragging = row;
    touch.card = element("div", "", "floating touch-card");
    touch.card.append(dot(row), element("small", row.id), element("span", row.title[lang]));
    demo.append(touch.card);
  }
  const left = Math.max(4, Math.min(x - touch.card.offsetWidth / 2, innerWidth - touch.card.offsetWidth - 4));
  touch.card.style.transform = "translate(" + left + "px," + (y - 60) + "px)";
  $(".target")?.classList.remove("target");
  document.elementFromPoint(x, y)?.closest(".cell")?.classList.add("target");
});
demo.addEventListener("pointerup", event => {
  if (touch?.id !== event.pointerId) return;
  if (touch.card) {
    // A synthetic click after a drop must not open the issue or schedule it twice.
    const {button} = touch;
    const suppress = click => click.stopImmediatePropagation();
    button.addEventListener("click", suppress, {once: true, capture: true});
    setTimeout(() => button.removeEventListener("click", suppress, true), 400);
    const cell = document.elementFromPoint(event.clientX, event.clientY)?.closest(".cell");
    if (cell && dragging) assign(dragging, Number(cell.dataset.day));
  }
  endTouch();
});
demo.addEventListener("pointercancel", event => {
  if (event.pointerId === touch?.id) endTouch();
});

document.addEventListener("dragend", clearDrag);
calendar.ondragover = event => {
  const cell = event.target.closest(".cell");
  if (!dragging || !cell) return;
  event.preventDefault();
  event.dataTransfer.dropEffect = "move";
  $(".target")?.classList.remove("target");
  cell.classList.add("target");
};
calendar.ondragleave = event => {
  if (!calendar.contains(event.relatedTarget)) $(".target")?.classList.remove("target");
};
calendar.ondrop = event => {
  const cell = event.target.closest(".cell");
  if (!dragging || !cell) return;
  event.preventDefault();
  assign(dragging, Number(cell.dataset.day));
};

function assign(issue, day, preview = false) {
  clearDrag();
  if (issue.day === day) return;
  lastAssignment = {issue, previous: issue.day};
  if (selection?.issue === issue) selection.issue = null;
  issue.day = day;
  render();
  if (!preview) {
    $("#undo").focus({preventScroll: true});
    $("#notice").scrollIntoView({block: "nearest"});
  }
}

function renderNotice() {
  const issue = lastAssignment?.issue;
  $("#notice").hidden = !issue;
  $("#notice span").textContent = issue ? issue.id + " · " +
    format(issue.day, {month:"short", day:"numeric"}) + t(" 마감", " due") : "";
}

function dismiss() {
  lastAssignment = null;
  renderNotice();
  $("#today").focus({preventScroll: true});
}
$("#undo").onclick = () => {
  if (!lastAssignment) return;
  const {issue, previous} = lastAssignment;
  issue.day = previous;
  if (selection?.issue === issue) selection.issue = null;
  lastAssignment = null;
  render();
  const restored = $('[data-issue="' + issue.id + '"]');
  (restored?.offsetWidth ? restored : $("#search") || $("#today")).focus({preventScroll: true});
};
$("#dismiss").onclick = dismiss;

function backToList() {
  const id = selection.issue.id;
  selection.issue = null;
  renderPanel();
  panel.querySelector('[data-issue="' + id + '"]').focus();
}

function closePanel() {
  const {origin, day} = selection;
  selection = null;
  renderPanel();
  const fallback = $('[data-day="' + day + '"] .date');
  (origin?.offsetWidth ? origin : fallback).focus();
}
$("#close").onclick = closePanel;
$("#demo").addEventListener("keydown", event => {
  if (event.isComposing || event.key !== "Escape" || event.target.matches("select")) return;
  if (dragging) endTouch();
  else if (event.target === $("#search") && search) return;
  else if (selection?.issue) backToList();
  else if (selection) closePanel();
});
panel.addEventListener("keydown", event => {
  if (!["ArrowDown", "ArrowUp"].includes(event.key) || selection?.issue || event.target.matches("input")) return;
  const rows = [...panel.querySelectorAll(".issue,.undated")];
  if (!rows.length) return;
  event.preventDefault();
  const index = rows.indexOf(document.activeElement);
  rows[index < 0 ? 0 : (index + (event.key === "ArrowDown" ? 1 : -1) + rows.length) % rows.length].focus();
});
calendar.addEventListener("keydown", event => {
  const step = {ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7}[event.key];
  if (!step) return;
  event.preventDefault();
  const day = Number(event.target.closest(".cell").dataset.day);
  $('[data-day="' + (day + step) + '"] .date')?.focus();
});

function move(month) {
  offset = month;
  selection = null;
  render();
  if (document.activeElement === document.body) $("#today").focus();
}
function apply(mine, team) {
  filters[space.selectedIndex] = {mine, team};
  if (selection) selection.issue = null;
  render();
}
$("#prev").onclick = () => move(offset - 1);
$("#next").onclick = () => move(offset + 1);
$("#today").onclick = () => move(0);
$("#mine").onclick = () => apply(true, filter().team);
$("#all").onclick = () => apply(false, filter().team);
team.onchange = () => apply(filter().mine, team.value);
space.onchange = () => {
  selection = lastAssignment = null;
  search = "";
  endTouch();
  render();
};
function reset(day = 16, setup) {
  offset = space.selectedIndex = 0;
  filters = Array.from(space.options, () => ({mine:true, team:""}));
  issues = sample.map(row => ({...row}));
  setup?.(issues);
  selection = {day};
  lastAssignment = null;
  search = "";
  endTouch();
  render();
}

function localize() {
  document.documentElement.lang = t("ko", "en");
  for (const node of document.querySelectorAll("[data-en]")) {
    node.dataset.ko ??= node.textContent;
    node.textContent = node.dataset[t("ko", "en")];
  }
  document.title = "Mogu — " + $("h1").textContent.trim();
  $("#language span").textContent = t("English", "한국어");
  $("#language span").lang = t("en", "ko");
  $(".chapters").ariaLabel = t("기능별 시연", "Feature demos");
  $("#prev").ariaLabel = t("이전 달", "Previous month");
  $("#next").ariaLabel = t("다음 달", "Next month");
  $("#close").ariaLabel = t("닫기", "Close");
  $("#dismiss").ariaLabel = t("알림 닫기", "Dismiss");
  space.ariaLabel = t("워크스페이스", "Workspace");
  team.ariaLabel = t("팀 필터", "Team filter");
  team.replaceChildren(new Option(t("필터", "Filter"), ""));
  for (const [id, name] of Object.entries(teams)) team.add(new Option(name[lang], id));
}
$("#language").onclick = () => {
  lang = 1 - lang;
  localize();
  render();
};
localize();
reset(16);
