// Injected into the hidden test window only. Each step waits for a real preview.
window.addEventListener("DOMContentLoaded", () => {
  const finish = result => window.__TAURI__.core.invoke("finish_test", { result });
  const initialModules = ["Alpha", "Beta", "Lambda"];
  const matchesSearch = name => /ph/i.test(name);
  let previewHeight;

  function checkCatalog(entered) {
    const upgrades = document.querySelectorAll(".upgradeGrid label");
    if (upgrades.length !== catalog.upgrades.length) throw Error("Upgrade grid");
    upgrades.forEach((label, i) => {
      const name = catalog.upgrades[i].name;
      if (label.querySelector("input").getAttribute("aria-label") !== name + " multiplier") {
        throw Error("Upgrade order: " + name);
      }
    });
    for (const [id, group] of [["modules", "modules"], ["dAugments", "darwinium"], ["lAugments", "logits"]]) {
      const buttons = document.querySelectorAll("#" + id + " .picks button");
      if (buttons.length !== catalog[group].length) throw Error("Grid size: " + group);
      buttons.forEach((button, i) => {
        const item = catalog[group][i];
        if (button.querySelector(".itemName").textContent !== item.name) throw Error("Shop order: " + item.name);
        if (button.getAttribute("aria-pressed") !== String(entered[group].includes(item.name))) {
          throw Error("Selection: " + item.name);
        }
        if (group === "modules") {
          if (getComputedStyle(button).getPropertyValue("--module-base").trim() !== item.colors.base) {
            throw Error("Module color: " + item.name);
          }
        } else if (!button.querySelector("img")) {
          throw Error("Missing thumbnail: " + item.name);
        }
      });
    }
  }

  const steps = [
    async () => {
      if (!isExample || !$('exportCard').disabled) throw Error("Sample behavior");
      for (const key of ["o","s","e"]) {
        const id = {o:"openCard",s:"saveCard",e:"exportCard"}[key];
        if (shortcut({key,metaKey:macOS,ctrlKey:!macOS}) !== id ||
            shortcut({key,metaKey:!macOS,ctrlKey:macOS}) ||
            !$(id).title.includes(macOS ? "⌘" : "Ctrl+")) throw Error("Shortcut "+key);
      }
      if (!$('artStatus').textContent || !$('artFolder').textContent) throw Error("Artwork location");
      if ($('finderHint').hidden === macOS) throw Error("Finder instructions");
      $('artwork').open = true;
      if ($('editor').scrollWidth > $('editor').clientWidth + 1) throw Error("Artwork panel overflow");
      $('artwork').open = false;
      previewHeight = $('preview').naturalHeight;
      await Promise.all([...document.querySelectorAll('aside img')].map(img => img.decode()));
      const entered = structuredClone(blank);
      entered.level = "95";
      entered.player = "繁體中文";
      entered.knowledge = "3.40e503";
      entered.customize = "2.25x";
      entered.modules = initialModules;
      entered.darwinium = ["Amoeba"];
      entered.logits = ["Giant Squid","Capybara"];
      entered.upgrades = [{name:"Land Boost",multiplier:"1.55"}];
      loadCard(entered);
      checkCatalog(entered);
    },
    () => {
      if ($('exportCard').disabled || isExample || $('preview').naturalWidth !== 1800) throw Error('Preview');
      for(const t of ['overview','logits','darwinium']) {
        tab(t);
        if ($('editor').scrollWidth > $('editor').clientWidth + 1) throw Error(t+' overflow');
      }
      if (document.querySelector('[data-total=entropy]').placeholder !== '×1.1' ||
          document.querySelector('[data-total=simulation_speed]').placeholder !== '×1.38') throw Error("Auto totals");
      tab("overview");
      const badges = document.querySelector('[data-field=event_badges]');
      badges.value = '217';
      badges.dispatchEvent(new Event('input'));
      if (document.querySelector('.upgrade input[aria-label="Land Boost multiplier"]').value !== '1.55') throw Error("Multiplier input");
      zoom('detail');
      follow(3);
      if ($('paper').scrollLeft === 0) throw Error("Column zoom " + [innerWidth, innerHeight, $('paper').clientWidth, $('paper').scrollWidth, $('preview').clientWidth]);
      zoom('fit');
    },
    () => {
      if (data.event_badges !== "217") throw Error("Badge input");
      tab("logits");
      document.querySelector('[data-to="customizePanel"]').click();
      if (section !== 4) throw Error("Customize preview position");
      const index = catalog.logits.findIndex(item => item.name === "Bacteriophage");
      document.querySelectorAll('#lAugments .picks button')[index].click();
    },
    () => {
      if (data.logits.join() !== "Bacteriophage,Capybara,Giant Squid") throw Error("Logits selection order");
      if (document.querySelector('[data-total=simulation_speed]').placeholder !== '×1.45') throw Error("Recalculate");
      tab("darwinium");
      const search = document.querySelector('#modules input');
      search.value = "PH";
      search.dispatchEvent(new Event("input"));
      const visible = [...document.querySelectorAll('#modules .picks button:not([hidden])')];
      const expected = catalog.modules.map(item => item.name).filter(matchesSearch);
      if (visible.map(button => button.querySelector(".itemName").textContent).join() !== expected.join() ||
          !visible[0].offsetWidth) throw Error("Module search");
      document.querySelector('#modules .pickerBar button').click();
    },
    () => {
      const selected = catalog.modules.map(item => item.name)
        .filter(name => initialModules.includes(name) || matchesSearch(name));
      if (data.modules.join() !== selected.join()) throw Error("Select matching modules");
      document.querySelector('#modules .pickerBar button').click();
    },
    () => {
      if (data.modules.join() !== initialModules.filter(name => !matchesSearch(name)).join()) throw Error("Deselect matching modules");
      const field = document.querySelector('[data-total=idea]');
      field.value="4.25";
      field.dispatchEvent(new Event("input"));
    },
    () => {
      if (data.total_overrides.idea !== "4.25") throw Error("Manual multiplier");
      const field = document.querySelector('[data-total=idea]');
      field.value="";
      field.dispatchEvent(new Event("input"));
    },
    () => {
      const field = document.querySelector('[data-total=idea]');
      if (data.total_overrides.idea || field.placeholder !== "×1.0") throw Error("Clear override");
      field.value="4.25";
      field.dispatchEvent(new Event("input"));
    },
    () => {
      if ($('preview').naturalHeight !== previewHeight) throw Error("Full catalog layout");
      finish("ok");
    }
  ];
  let step = 0;
  document.getElementById("preview").addEventListener("load", async () => {
    try {
      await steps[step++]();
    } catch (error) {
      finish("Step " + step + ": " + error);
    }
  });
});
