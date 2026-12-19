"use strict";

const version = "0.0.1";
const releases = "https://github.com/mogu-app/mogu/releases";
const $ = selector => document.querySelector(selector);
$("#release").href = `${releases}/tag/v${version}`;
["macos-arm64.dmg", "windows-x64.msi"].forEach((suffix, index) => {
  const row = document.querySelectorAll(".platform")[index];
  const file = `${releases}/download/v${version}/Mogu-${version}-${suffix}`;
  row.querySelector(".installer").href = file;
  row.querySelector(".checksum").href = file + ".sha256";
  row.querySelector(".checksum").ariaLabel = row.querySelector("h3").textContent + " SHA-256";
});

const teams = {
  APP: ["앱", "App"],
  WEB: ["웹", "Web"],
  DES: ["디자인", "Design"],
};
const states = [
  ["할 일", "Todo"], ["진행 중", "In progress"], ["검토 중", "In review"], ["완료", "Done"],
];
// Fictional snapshot. Day numbers are relative to December 1, including adjacent months.
const issues = [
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
].map(([day, id, state, owner, ko, en]) => ({
  day, id, state, owner, title: [ko, en], team: id.split("-")[0],
}));

let lang = 0;
let offset = 0;
let mine = true;
let selection = null;
const team = $("#team");
const panel = $("aside");
const calendar = $("#calendar");
const t = (ko, en) => lang ? en : ko;
const date = day => new Date(2026, 11, day);
const format = (day, options) => date(day).toLocaleDateString(t("ko-KR", "en-US"), options);
const fullDate = day => format(day, { dateStyle: "full" });
const owner = issue => issue.owner || t("나", "Me");
const visible = issue => (!mine || !issue.owner) && (!team.value || team.value === issue.team);

function element(tag, text, className) {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  if (className) node.className = className;
  return node;
}

function dot(issue) {
  return element("i", "", "state-" + issue.state);
}

function issueButton(issue, list) {
  const button = element("button", "", "issue");
  button.dataset.issue = issue.id;
  button.append(dot(issue), element("small", issue.id), element("span", issue.title[lang]));
  if (list) button.append(element("small", owner(issue)));
  button.title = [issue.id, issue.title[lang], states[issue.state][lang], owner(issue)].join(" · ");
  button.ariaLabel = fullDate(issue.day) + " " + button.title;
  button.onclick = () => openPanel(issue.day, issue, list, button);
  return button;
}

function dayCell(day, adjacent) {
  const rows = issues.filter(issue => issue.day === day && visible(issue));
  const cell = element("div", "", adjacent ? "cell adjacent" : "cell");
  cell.dataset.day = day;
  const button = element("button", "", "date");
  const holiday = {25: t("성탄절", "Christmas"), 32: t("신정", "New Year’s Day")}[day];
  if (holiday || date(day).getDay() === 0) button.classList.add("red");
  button.append(element("span", String(date(day).getDate()), day === 19 ? "today" : ""));
  if (holiday) button.append(element("small", holiday));
  const dots = element("div", "", "dots");
  dots.append(...rows.map(dot));
  button.append(dots);
  button.ariaLabel = [fullDate(day), holiday, t(`${rows.length}건`, `${rows.length} due`)].filter(Boolean).join(", ");
  button.onclick = () => openPanel(day, null, true, button);
  cell.append(button);
  cell.onclick = event => {
    if (event.target === cell) button.click();
  };
  for (const issue of rows.slice(0, 2)) cell.append(issueButton(issue, false));
  if (rows.length > 2) {
    const more = element("button", "+" + (rows.length - 2) + t("개 더 보기", " more"), "more");
    more.onclick = () => openPanel(day, null, true, more);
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
  $("#mine").ariaPressed = String(mine);
  $("#all").ariaPressed = String(!mine);
  const count = issues.filter(issue => visible(issue) && issue.day >= first && issue.day <= last).length;
  $("#count").textContent = t(`마감 ${count}건`, `${count} due`);
  calendar.replaceChildren();
  for (let i = 0; i < 7; i++) {
    calendar.append(element("div", format(6 + i, {weekday: "short"}), i ? "weekday" : "weekday red"));
  }
  for (let day = first - start.getDay(); day <= last + 6 - end.getDay(); day++) {
    calendar.append(dayCell(day, day < first || day > last));
  }
  if (selection) {
    const {day, origin} = selection;
    const selector = origin.dataset.issue
      ? `[data-issue="${origin.dataset.issue}"]`
      : origin.matches(".more") ? ".more" : ".date";
    selection.origin = $(`[data-day="${day}"] ${selector}`);
    showPanel();
  }
}

function openPanel(day, issue, list, origin) {
  selection = {day, issue, list, origin: panel.contains(origin) ? selection.origin : origin};
  showPanel();
  $("#heading").focus();
  panel.scrollIntoView({block: "nearest"});
}

function showPanel() {
  const {day, issue, list} = selection;
  $(".selected")?.classList.remove("selected");
  $(`[data-day="${day}"]`).classList.add("selected");
  panel.hidden = false;
  const content = $("#content");
  const heading = element("h3", issue ? issue.title[lang] : fullDate(day));
  heading.id = "heading";
  heading.tabIndex = -1;
  content.replaceChildren();
  if (!issue) {
    const rows = issues.filter(row => row.day === day && visible(row));
    content.append(heading, element("p", t(`마감 ${rows.length}건`, `${rows.length} due`)));
    for (const row of rows) content.append(issueButton(row, true));
    return;
  }
  if (list) {
    const back = element("button", t("‹ 날짜 목록", "‹ Back to date"));
    back.onclick = backToList;
    content.append(back);
  }
  content.append(element("p", issue.id), heading);
  const details = element("dl");
  for (const [label, value] of [
    [t("상태", "Status"), states[issue.state][lang]],
    [t("팀", "Team"), teams[issue.team][lang]],
    [t("담당자", "Assignee"), owner(issue)],
    [t("프로젝트", "Project"), issue.team === "APP" ? "Orbit" : "Bloom"],
    [t("마감일", "Due date"), fullDate(day)],
  ]) {
    const field = element("dd", value);
    if (!details.childElementCount) field.prepend(dot(issue));
    details.append(element("dt", label), field);
  }
  content.append(details);
}

function backToList() {
  const id = selection.issue.id;
  selection.issue = null;
  showPanel();
  panel.querySelector(`[data-issue="${id}"]`).focus();
}

function closePanel(restore = true) {
  if (!selection) return;
  const {origin, day} = selection;
  selection = null;
  panel.hidden = true;
  $(".selected")?.classList.remove("selected");
  if (restore) (origin.offsetWidth ? origin : $(`[data-day="${day}"] .date`)).focus();
}

$("#close").onclick = () => closePanel();
document.addEventListener("keydown", event => {
  if (event.isComposing || !selection || event.key !== "Escape" || event.target === team) return;
  if (selection.list && selection.issue) backToList();
  else closePanel();
});
panel.addEventListener("keydown", event => {
  if (!["ArrowDown", "ArrowUp"].includes(event.key) || selection.issue) return;
  const rows = [...panel.querySelectorAll(".issue")];
  if (!rows.length) return;
  event.preventDefault();
  const index = rows.indexOf(document.activeElement);
  rows[index < 0 ? 0 : (index + (event.key === "ArrowDown" ? 1 : -1) + rows.length) % rows.length].focus();
});
calendar.addEventListener("focusin", () => {
  if (getComputedStyle(panel).position === "absolute") closePanel(false);
});
calendar.addEventListener("keydown", event => {
  const step = {ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7}[event.key];
  if (!step) return;
  event.preventDefault();
  const day = Number(event.target.closest(".cell").dataset.day);
  $(`[data-day="${day + step}"] .date`)?.focus();
});

function update(month, personal) {
  closePanel(false);
  offset = month;
  mine = personal;
  render();
  if (month !== 0 && document.activeElement === document.body) $("#today").focus();
}
$("#prev").onclick = () => update(offset - 1, mine);
$("#next").onclick = () => update(offset + 1, mine);
$("#today").onclick = () => update(0, mine);
$("#mine").onclick = () => update(offset, true);
$("#all").onclick = () => update(offset, false);
team.onchange = () => update(offset, mine);

function localize() {
  document.documentElement.lang = t("ko", "en");
  for (const node of document.querySelectorAll("[data-en]")) {
    node.dataset.ko ??= node.textContent;
    node.textContent = node.dataset[t("ko", "en")];
  }
  document.title = "Mogu — " + $("h1").textContent;
  $("#language span").textContent = t("English", "한국어");
  $("#language span").lang = t("en", "ko");
  $("#release").textContent = `v${version} Alpha · ` + t("릴리스 노트 ↗", "Release notes ↗");
  $("#prev").ariaLabel = t("이전 달", "Previous month");
  $("#next").ariaLabel = t("다음 달", "Next month");
  $("#close").ariaLabel = t("닫기", "Close");
  team.ariaLabel = t("팀", "Team");
  const current = team.value;
  team.replaceChildren(new Option(t("모든 팀", "All teams"), ""));
  for (const [id, name] of Object.entries(teams)) team.add(new Option(name[lang], id));
  team.value = current;
  render();
}
$("#language").onclick = () => {
  lang = 1 - lang;
  localize();
};
localize();
