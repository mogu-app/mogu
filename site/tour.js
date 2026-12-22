// Four independent scenes share the same controls and issue data as the interactive demo.
(() => {
  const demo = $("#demo");
  const film = $(".film");
  const cursor = $(".cursor");
  const card = $(".floating");
  const popup = $(".popup");
  const pulse = $(".pulse");
  const watch = $("#watch");
  const chapters = [...document.querySelectorAll("[data-part]")];
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const tips = [
    ["미지정 이슈를 날짜에 끌어 놓거나 목록의 ＋를 누르세요.", "Drag an unscheduled issue onto a date or press + to use the selected day."],
    ["이슈를 다른 날짜로 끌어 마감일을 옮기세요.", "Drag an issue to another date to move its deadline."],
    ["이슈를 열고 상태를 바꿔 보세요.", "Open an issue and change its status."],
    ["필터에서 팀을 골라 일정을 좁혀 보세요.", "Choose a team in the filter to see its deadlines."],
  ];
  let part = 0;
  let playing = false;
  let frame;
  let firstView;

  function controls() {
    chapters.forEach((button, i) => button.ariaPressed = String(i === part));
    $("#caption").textContent = tips[part][lang];
    const label = playing ? t("시연 중지", "Stop demo") : t("다시 보기", "Replay");
    watch.ariaLabel = label;
    $("#watch span").textContent = label;
    $("#watch use").setAttribute("href", playing ? "#stop" : "#reset");
  }

  function stop() {
    firstView?.disconnect();
    firstView = null;
    if (!playing) return;
    playing = false;
    cancelAnimationFrame(frame);
    film.hidden = card.hidden = popup.hidden = pulse.hidden = true;
    demo.querySelectorAll(".lifting,.target").forEach(node => node.classList.remove("lifting", "target"));
    controls();
  }

  function prepare() {
    stop();
    let row;
    reset(part < 2 ? 16 : 18, rows => {
      row = rows.find(issue => issue.id === "APP-28");
      if (part > 0) row.day = part === 1 ? 16 : 18;
      if (part === 3) row.state = 2;
    });
    controls();
    return row;
  }

  function point(node, x = .5, y = .5) {
    const box = node.getBoundingClientRect();
    const origin = film.getBoundingClientRect();
    return [box.left - origin.left + box.width * x, box.top - origin.top + box.height * y];
  }

  function tap([x, y]) {
    if (reduced.matches) return;
    pulse.hidden = true;
    pulse.style.left = x - 6 + "px";
    pulse.style.top = y - 6 + "px";
    pulse.getBoundingClientRect();
    pulse.hidden = false;
  }

  // The scripted menu mirrors a native select. A real pointer can take over mid-scene.
  function menu(select, index, status) {
    const [x, y] = point(select, 1, 1);
    popup.replaceChildren(...Array.from(select.options, (option, i) => {
      const line = element("div", option.textContent, i === select.selectedIndex ? "check" : "");
      line.dataset.option = i;
      if (status) line.prepend(dot({state: i}));
      return line;
    }));
    popup.hidden = false;
    popup.style.left = Math.min(x - popup.offsetWidth, film.clientWidth - popup.offsetWidth - 8) + "px";
    popup.style.top = Math.min(y + 5, film.clientHeight - popup.offsetHeight - 6) + "px";
    return popup.children[index];
  }

  function play(requested = false) {
    const row = prepare();
    if (requested && demo.getBoundingClientRect().bottom > innerHeight) {
      demo.scrollIntoView({block: "start", behavior: "instant"});
    }
    film.hidden = false;
    const targetDay = part ? 18 : 16;
    const cell = $('[data-day="' + targetDay + '"]');
    const source = $('.cell [data-issue="APP-28"]');
    const item = source?.offsetWidth ? source : $('aside [data-issue="APP-28"]');
    const start = point(calendar, .60, .31);
    const pick = point(part === 3 ? $("#all") : item);
    const destination = point(cell);
    let position = start;
    let next = 0;
    const steps = [];
    function after(ms, action) { steps.push({ms, action}); }
    function moveTo(from, to, startTime, duration, arc = 0) {
      if (reduced.matches) return to;
      const t = Math.max(0, Math.min(1, (elapsed - startTime) / duration));
      const f = t * t * (3 - 2 * t);
      return [from[0] + (to[0] - from[0]) * f, from[1] + (to[1] - from[1]) * f - arc * Math.sin(f * Math.PI)];
    }

    let field, option;
    if (part < 2) {
      after(1060, () => {
        tap(pick);
        item.classList.add("lifting");
        card.replaceChildren(dot(row), element("small", row.id), element("span", row.title[lang]));
        card.hidden = false;
      });
      after(2080, () => cell.classList.add("target"));
      after(2670, () => {
        card.hidden = true;
        tap(destination);
        assign(row, targetDay, true);
      });
    } else {
      after(1050, () => {
        tap(pick);
        if (part === 2) {
          selection = {day: row.day, issue: row};
          renderPanel();
        } else {
          apply(false, "");
        }
        field = point(part === 2 ? $("dd select") : team);
      });
      after(1990, () => {
        tap(field);
        option = menu(part === 2 ? $("dd select") : team, part === 2 ? 2 : 1, part === 2);
      });
      after(2510, () => option.classList.add("lit"));
      after(2870, () => {
        tap(point(option));
        popup.hidden = true;
        if (part === 2) {
          row.state = 2;
          render();
        } else {
          apply(false, row.team);
        }
      });
    }

    playing = true;
    controls();
    const began = performance.now();
    let elapsed;
    function tick(now) {
      elapsed = now - began;
      while (next < steps.length && elapsed >= steps[next].ms) steps[next++].action();
      if (elapsed >= 3460) return stop();
      if (part < 2 && elapsed > 1060) {
        position = moveTo(pick, destination, 1300, 1150, 40);
        if (!card.hidden) {
          const left = Math.max(6, Math.min(position[0] - card.offsetWidth / 2, film.clientWidth - card.offsetWidth - 6));
          card.style.transform = "translate(" + left + "px," + (position[1] - card.offsetHeight - 9) + "px)";
        }
      } else if (option && !popup.hidden) {
        position = moveTo(field, point(option), 2120, 510);
      } else if (field && !option) {
        position = moveTo(pick, field, 1250, 590, 12);
      } else if (!option) {
        position = moveTo(start, pick, 170, 690, 16);
      }
      cursor.style.transform = "translate(" + (position[0] - 2) + "px," + (position[1] - 2) + "px)";
      cursor.style.opacity = Math.min(1, (3460 - elapsed) / 340);
      frame = requestAnimationFrame(tick);
    }
    tick(began);
  }

  chapters.forEach((button, i) => button.onclick = () => {
    part = i;
    play(true);
  });
  watch.onclick = () => playing ? stop() : play(true);
  $("#restart").onclick = prepare;
  $("#language").addEventListener("click", () => { stop(); controls(); });
  // Keep the menu mounted through the click. Touch browsers may otherwise retarget
  // the synthetic click to the day underneath the menu.
  demo.addEventListener("pointerdown", event => {
    if (event.button === 0 && popup.contains(event.target)) {
      window.addEventListener("pointerup", release => {
        if (playing && !popup.contains(release.target)) stop();
      }, {once: true, capture: true});
      cancelAnimationFrame(frame);
      cursor.style.opacity = 0;
    } else {
      stop();
    }
  }, true);
  popup.addEventListener("pointercancel", stop);
  popup.onclick = event => {
    const option = event.target.closest("[data-option]");
    const select = part === 2 ? $("dd select") : team;
    stop();
    if (option) {
      select.selectedIndex = Number(option.dataset.option);
      select.dispatchEvent(new Event("change", {bubbles: true}));
    }
  };
  for (const type of ["keydown", "dragstart", "input", "change"]) {
    demo.addEventListener(type, stop, true);
  }
  demo.addEventListener("focusin", event => { if (event.target !== demo) stop(); });
  window.addEventListener("resize", () => { if (playing) stop(); });
  document.addEventListener("visibilitychange", () => { if (document.hidden && playing) stop(); });
  reduced.addEventListener("change", stop);
  controls();
  if (!reduced.matches && "IntersectionObserver" in window) {
    firstView = new IntersectionObserver(entries => {
      if (firstView && entries.some(entry => entry.intersectionRatio >= .6)) play();
    }, {threshold: .6});
    firstView.observe(demo);
  }
})();
