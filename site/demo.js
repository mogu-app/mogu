"use strict";

const $ = selector => document.querySelector(selector);

const teams = {
  APP: ["앱", "App"],
  WEB: ["웹", "Web"],
  DES: ["디자인", "Design"],
};
const projects = {APP: ["Atlas", "Atlas"], WEB: ["Boreal", "Boreal"], DES: ["Canvas", "Canvas"]};
const today = 22;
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
  [24, "WEB-21", 0, "", "빠른 검색", "Quick search"],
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
let offset, issues, filters, selection, search, lastAssignment, hiddenIssue, dragging;
const t = (ko, en) => lang ? en : ko;
const date = day => new Date(2026, 11, day);
const format = (day, options) => date(day).toLocaleDateString(t("ko-KR", "en-US"), options);
const fullDate = day => format(day, { dateStyle: "full" });
function numericDate(day) {
  const d = date(day);
  return [d.getFullYear(), d.getMonth() + 1, d.getDate()].map(n => String(n).padStart(2, "0")).join(". ") + ".";
}
function dateLabel(day) {
  const weekday = format(day, {weekday: "short"});
  return t(numericDate(day) + "(" + weekday + ")",
    format(day, {weekday: "short", month: "short", day: "numeric", year: "numeric"}));
}
const owner = issue => issue.owner === null ? t("미지정", "Unassigned") : issue.owner || t("나", "Me");
const filter = () => filters[space.selectedIndex];
const visible = issue => issue.space === space.selectedIndex && (!filter().mine || issue.owner === "")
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
  if (list) button.append(dot(issue), summary(issue), icon("left"));
  else button.append(dot(issue), element("small", issue.id), element("span", issue.title[lang]));
  button.title = [issue.id, issue.title[lang], states[issue.state][lang], owner(issue)].join(" · ");
  if (issue === selection?.issue) button.setAttribute("aria-current", "true");
  button.ariaLabel = fullDate(issue.day) + " " + button.title;
  button.onclick = () => openPanel(issue.day, issue, list ? selection.origin : button, list);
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
  button.append(element("span", String(date(day).getDate()), day === today ? "today" : ""));
  if (holiday) button.append(element("small", holiday));
  button.title = holiday || fullDate(day);
  button.ariaLabel = [fullDate(day), holiday, rows.length + t("건", " due")].filter(Boolean).join(", ");
  button.onclick = () => openPanel(day, null, button);
  const add = element("button", "", "add");
  add.append(icon("plus"));
  add.ariaLabel = fullDate(day) + t(" 새 이슈", " New issue");
  add.onclick = () => openComposer(day, add);
  cell.append(button, add, element("div", "", "cards"));
  cell.onclick = event => { if (event.target === cell) button.click(); };
  return cell;
}

// Match the native grid's 24px cards, 2px gaps and reserved final overflow slot.
let gridLayout;
function layoutGrid() {
  const weeks = Number(calendar.style.getPropertyValue("--weeks"));
  if (!weeks) return;
  const height = (calendar.clientHeight - 34) / weeks - 1;
  const width = (calendar.clientWidth - 6) / 7;
  const capacity = width < 64 ? 1 : Math.max(1, Math.floor((height - 42) / 26));
  const layout = [capacity, width < 64, width < 132].join("/");
  if (layout === gridLayout) return;
  gridLayout = layout;
  for (const cell of calendar.querySelectorAll(".cell")) {
    const day = Number(cell.dataset.day);
    const rows = dueOn(day);
    const cards = cell.querySelector(".cards");
    const count = rows.length > capacity ? capacity - 1 : rows.length;
    const focused = cards.contains(document.activeElement) && document.activeElement;
    cards.replaceChildren(...rows.slice(0, count).map(row => issueButton(row, false)));
    if (rows.length > count) {
      const rest = "+" + (rows.length - count);
      const label = rest + t("개 더 보기", " more");
      const more = element("button", width < 132 ? rest : label, "more");
      more.ariaLabel = fullDate(day) + " " + label;
      more.onclick = () => openPanel(day, null, more);
      cards.append(more);
    }
    if (focused) {
      const card = [...cards.children].find(node => node.dataset.issue === focused.dataset.issue);
      (card || cards.querySelector(".more") || cell.querySelector(".date")).focus({preventScroll: true});
    }
  }
}
new ResizeObserver(layoutGrid).observe(calendar);

function addDemoIssue(draft) {
  const serial = Math.max(0, ...issues.filter(row => row.team === draft.team)
    .map(row => Number(row.id.split("-")[1]))) + 1;
  const issue = {...draft, id: draft.team + "-" + serial, title: [draft.title, draft.title], space: space.selectedIndex};
  issues.push(issue);
  selection = {day: issue.day};
  hiddenIssue = visible(issue) ? null : issue;
  render();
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
  gridLayout = null;
  calendar.style.setProperty("--weeks", Math.ceil((start.getDay() + end.getDate()) / 7));
  calendar.replaceChildren();
  for (let i = 0; i < 7; i++) {
    calendar.append(element("div", format(6 + i, {weekday: "short"}), i ? "weekday" : "weekday red"));
  }
  for (let day = first - start.getDay(); day <= last + 6 - end.getDay(); day++) {
    calendar.append(dayCell(day, day < first || day > last));
  }
  renderPanel();
  layoutGrid();
}

function openPanel(day, issue, origin, viaList = false) {
  selection = {day, issue, origin, viaList};
  renderPanel();
  $("#heading").focus({preventScroll: true});
  $("#heading").scrollIntoView({block: "nearest", behavior: "instant"});
}

// Share the native-style preview across the tour, mouse and touch paths.
function previewDrag(card, issue, target) {
  const title = element("div");
  title.append(dot(issue));
  if (issue.day !== null) title.append(element("span", issue.id));
  title.append(element("span", issue.title[lang]));
  const dates = element("small");
  dates.append(element("span", issue.day === null ? issue.id : numericDate(issue.day)));
  if (issue.day !== null) dates.append("→");
  if (target !== null) dates.append(element("mark", numericDate(target)));
  const note = target !== null && target === issue.day ? t("현재 마감일", "Current due date")
    : t("앱에서 옮기면 Linear 마감일도 바뀝니다", "In the app, this updates Linear too");
  card.replaceChildren(title, dates, element("small", note));
}
function positionDrag(card, x, y, width) {
  const left = Math.max(0, Math.min(x + 12, width - 260));
  card.style.transform = "translate(" + left + "px," + (y < 108 ? y + 14 : y - 108) + "px)";
}
let pointerCard;
function trackDrag(x, y, cell) {
  if (!pointerCard) {
    pointerCard = element("div", "", "floating touch-card");
    pointerCard.setAttribute("aria-hidden", "true");
    demo.append(pointerCard);
  }
  const day = cell?.dataset.day || "";
  if (pointerCard.dataset.day !== day) {
    pointerCard.dataset.day = day;
    previewDrag(pointerCard, dragging, day ? Number(day) : null);
    $(".target")?.classList.remove("target");
    cell?.classList.add("target");
  }
  positionDrag(pointerCard, x, y, innerWidth);
}

function enableDrag(button, issue) {
  button.dataset.issue = issue.id;
  button.draggable = true;
  button.ondragstart = event => {
    dragging = issue;
    const blank = element("canvas");
    blank.width = blank.height = 1;
    event.dataTransfer.setDragImage(blank, 0, 0);
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", issue.id);
  };
}

function clearDrag() {
  dragging = null;
  pointerCard?.remove();
  pointerCard = null;
  $(".target")?.classList.remove("target");
}
// Touch browsers do not consistently support HTML drag events. Leave the
// unscheduled list scrollable except for its handle, and keep a tap on + intact.
const demo = $("#demo");
let touch;
function endTouch() {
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
  if (!dragging) {
    if (Math.hypot(x - touch.x, y - touch.y) < 7) return;
    const row = issues.find(issue => issue.id === touch.button.dataset.issue);
    touch.button.setPointerCapture(event.pointerId);
    dragging = row;
  }
  trackDrag(x, y, document.elementFromPoint(x, y)?.closest(".cell"));
});
demo.addEventListener("pointerup", event => {
  if (touch?.id !== event.pointerId) return;
  if (dragging) {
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
document.addEventListener("dragover", event => {
  if (!dragging) return;
  const cell = event.target.closest(".cell");
  trackDrag(event.clientX, event.clientY, cell);
  if (cell) {
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
  }
});
calendar.ondrop = event => {
  const cell = event.target.closest(".cell");
  if (!dragging || !cell) return;
  event.preventDefault();
  assign(dragging, Number(cell.dataset.day));
};

function assign(issue, day, preview = false) {
  clearDrag();
  if (issue.day === day) return;
  hiddenIssue = null;
  lastAssignment = {issue, previous: issue.day};
  if (selection?.issue === issue) selection.issue = null;
  issue.day = day;
  render();
  if (!preview) {
    $("#undo").focus({preventScroll: true});
    $("#notice").scrollIntoView({block: "nearest", behavior: "instant"});
  }
}

function renderNotice() {
  if (hiddenIssue && !visible(hiddenIssue)) {
    $("#notice span").textContent = hiddenIssue.id + t(" 생성됨 · 현재 필터에서 숨김", " created · Hidden by filters");
    $("#notice").hidden = false;
    $("#undo").hidden = true;
    return;
  }
  hiddenIssue = null;
  const issue = lastAssignment?.issue;
  $("#undo").hidden = false;
  $("#notice").hidden = !issue;
  if (!issue) return;
  const previous = lastAssignment.previous;
  const short = day => format(day, {month: "short", day: "numeric"});
  const label = previous !== null && date(previous).getFullYear() !== date(issue.day).getFullYear()
    ? numericDate : short;
  const dates = previous === null ? dateLabel(issue.day) : label(previous) + " → " + label(issue.day);
  $("#notice span").textContent = issue.id + " · " + dates;
}

function dismiss() {
  if (hiddenIssue) hiddenIssue = null;
  else lastAssignment = null;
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

$("#demo").addEventListener("keydown", event => {
  if (event.key !== "Escape" || event.repeat || event.isComposing) return;
  if ($("#composer") || event.target.matches("select")) return;
  if (dragging) endTouch();
  else if (event.target === $("#search") && search) return;
  else if (selection?.issue && selection.viaList) backToList();
  else if (selection) closePanel();
});
panel.addEventListener("keydown", event => {
  if (!["ArrowDown", "ArrowUp"].includes(event.key) || selection?.issue || event.target.matches("input,[role=separator]")) return;
  const rows = [...panel.querySelectorAll(".issue,.results:not([hidden]) .undated")];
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
  if (selection?.issue && !visible(selection.issue)) selection.issue = null;
  render();
}
$("#prev").onclick = () => move(offset - 1);
$("#next").onclick = () => move(offset + 1);
$("#today").onclick = () => move(0);
$("#mine").onclick = () => apply(true, filter().team);
$("#all").onclick = () => apply(false, filter().team);
team.onchange = () => apply(filter().mine, team.value);
space.onchange = () => {
  selection = lastAssignment = hiddenIssue = null;
  resetPanelSize();
  search = "";
  endTouch();
  render();
};
function reset(day = 16, setup) {
  offset = space.selectedIndex = 0;
  filters = Array.from(space.options, () => ({mine:true, team:""}));
  issues = sample.map(row => ({...row, project: projects[row.team]}));
  resetPanelSize();
  setup?.(issues);
  selection = {day};
  hiddenIssue = lastAssignment = null;
  search = "";
  endTouch();
  render();
}

function localize() {
  document.documentElement.lang = t("ko", "en");
  for (const node of document.querySelectorAll("[data-en]")) {
    const field = node.tagName === "META" ? "content" : "textContent";
    node.dataset.ko ??= node[field];
    node[field] = node.dataset[t("ko", "en")];
  }
  document.title = "Mogu — " + $("h1").textContent.trim();
  $("#permissions").hash = t("", "english");
  $("#language span").textContent = t("English", "한국어");
  $("#language span").lang = t("en", "ko");
  $(".chapters").ariaLabel = t("기능별 시연", "Feature demos");
  $("#prev").ariaLabel = t("이전 달", "Previous month");
  $("#next").ariaLabel = t("다음 달", "Next month");
  $("#refresh").title = $("#refresh").ariaLabel = t("새로고침", "Refresh");
  $("#resize").ariaLabel = t("사이드바 너비", "Sidebar width");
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
  if (location.protocol === "https:" || location.protocol === "http:") {
    const url = new URL(location.href);
    url.searchParams.set("lang", document.documentElement.lang);
    history.replaceState(history.state, "", url);
  }
};

$("#refresh").onclick = () => {
  render();
  const status = $("#refresh-status");
  status.textContent = t("새로고침 완료", "Refreshed");
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
    $("#refresh svg").animate([{transform: "rotate(0deg)"}, {transform: "rotate(360deg)"}], 420);
  }
};
$("#sidebar").onclick = () => {
  if (selection) return closePanel();
  if (offset) move(0);
  openPanel(today, null, $("#sidebar"));
};
