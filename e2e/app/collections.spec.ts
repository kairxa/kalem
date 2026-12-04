import type { Page } from "@playwright/test";

import { SAMPLE_COLLECTIONS } from "../../src/dev/mock-backend";
import type { Collection } from "../../src/lib/ipc/index";
import { expect, test } from "../fixtures";
import {
  appCalls,
  callsSince,
  diffLines,
  ipcMark,
  mock,
  timers,
  waitForIpc,
} from "../helpers/ipc";
import { optionsOf, pickOption } from '../helpers/select';
import {
  cardDrag,
  cardTitles,
  digits,
  openCardMenu,
  openRowMenu,
  openSample,
  openScene,
  ui,
} from "../helpers/ui";

const NEEDS = SAMPLE_COLLECTIONS.manual;
const KAI = SAMPLE_COLLECTIONS.smart;

async function withCollections(page: Page) {
  const u = await openSample(page);
  await u.spineCollections.click();
  await expect(u.collections).toBeVisible();
  return u;
}

const collectionsFile = async (page: Page) =>
  (await mock.disk(page))["collections.yaml"] ?? "";

async function closeMenus(page: Page) {
  for (let i = 0; i < 4 && (await page.getByRole("menu").count()); i++)
    await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);
}

test.describe("Contents (DoD 17)", () => {
  test("a Collections section between the manuscript and the trash, with tinted icon tiles", async ({
    page,
  }) => {
    const u = await withCollections(page);
    await expect(u.collectionRows).toHaveCount(2);
    await expect(u.collectionRow(NEEDS.name)).toHaveAttribute(
      "data-collection-id",
      NEEDS.id,
    );
    await expect(u.collectionRow(NEEDS.name)).toHaveAttribute(
      "data-kind",
      "manual",
    );
    await expect(u.collectionRow(KAI.name)).toHaveAttribute(
      "data-kind",
      "smart",
    );
    await expect(
      u.collectionRow(NEEDS.name).locator("[data-icon]").first(),
    ).toHaveAttribute("data-icon", /stack|collection/);
    await expect(
      u.collectionRow(KAI.name).locator("[data-icon]").first(),
    ).toHaveAttribute("data-icon", /search|research/);
    await expect(
      u.collectionRow(NEEDS.name).locator("[data-tint]").first(),
    ).toHaveAttribute("data-tint", "shu");
    await expect(u.collectionNew).toBeVisible();
    await expect(u.collectionNewSmart).toBeVisible();
    const y = async (l: ReturnType<typeof ui>["tree"]) =>
      (await l.boundingBox())!.y;
    expect(await y(u.tree)).toBeLessThan(await y(u.collections));
    expect(await y(u.collections)).toBeLessThan(await y(u.trashList));
  });

  test("New collection creates one line in collections.yaml and renames inline", async ({
    page,
  }) => {
    const u = await withCollections(page);
    const before = await collectionsFile(page);
    let mark = await ipcMark(page);
    await u.collectionNew.click();
    const created = await waitForIpc(page, "collection_save", { since: mark });
    await expect(u.collectionRename).toBeFocused();
    await u.collectionRename.fill("Revisi akhir");
    mark = await ipcMark(page);
    await u.collectionRename.press("Enter");
    await waitForIpc(page, "collection_save", { since: mark });
    await expect(u.collectionRow("Revisi akhir")).toBeVisible();
    const id = (created.result as { id: string }).id;
    expect(diffLines(before, await collectionsFile(page))).toEqual({
      removed: [],
      added: [`- { id: ${id}, name: Revisi akhir, kind: manual }`],
    });
  });

  test("the row menu renames, recolours and deletes", async ({ page }) => {
    const u = await withCollections(page);
    await u.collectionRow(KAI.name).hover();
    await u.collectionMenu(KAI.name).click();
    await expect(
      page.getByRole("menuitem", { name: "Edit search" }),
    ).toBeVisible();
    await page.getByRole("menuitem", { name: "Rename" }).click();
    await u.collectionRename.fill("Kai saja");
    await u.collectionRename.press("Enter");
    await expect(u.collectionRow("Kai saja")).toBeVisible();
    await u.collectionRow("Kai saja").hover();
    await u.collectionMenu("Kai saja").click();
    await page.getByRole("menuitem", { name: "Colour" }).click();
    const mark = await ipcMark(page);
    await page.getByRole("menuitemradio", { name: /kaki/i }).click();
    await waitForIpc(page, "collection_save", { since: mark });
    expect(await collectionsFile(page)).toContain(
      `- { id: ${KAI.id}, name: Kai saja, kind: smart, color: kaki, `,
    );
    await u.collectionRow("Kai saja").hover();
    await u.collectionMenu("Kai saja").click();
    const mark2 = await ipcMark(page);
    await page.getByRole("menuitem", { name: "Delete" }).click();
    await expect(
      page.getByRole("menuitem", { name: "Delete “Kai saja” for good?" }),
    ).toBeFocused();
    await expect(u.collectionRow("Kai saja")).toHaveCount(1);
    expect(await callsSince(page, "collection_delete", mark2)).toHaveLength(0);
    await page
      .getByRole("menuitem", { name: "Delete “Kai saja” for good?" })
      .click();
    await expect(u.collectionRow("Kai saja")).toHaveCount(0);
    expect(await collectionsFile(page)).not.toContain(KAI.id);
  });
});

test.describe("manual collections (DoD 17)", () => {
  test("a manual board keeps the collection order; drag and Alt+arrows reorder items, never node_move", async ({
    page,
  }) => {
    const u = await withCollections(page);
    await u.collectionRow(NEEDS.name).click();
    await expect(u.app).toHaveAttribute("data-view", "corkboard");
    await expect(u.corkboard).toHaveAttribute(
      "data-scope",
      `collection:${NEEDS.id}`,
    );
    await expect(u.bands).toHaveCount(1);
    await expect(u.bands.first()).toHaveAttribute(
      "data-collection-id",
      NEEDS.id,
    );
    await expect(u.boardTitle).toHaveText(NEEDS.name);
    await expect.poll(() => cardTitles(page)).toEqual(["Cap Pos", "Platform at Dusk"]);
    const ids = await Promise.all(
      ["Cap Pos", "Platform at Dusk"].map((t) => mock.findId(page, t)),
    );

    const mark = await ipcMark(page);
    await cardDrag(
      page,
      u.card("Platform at Dusk"),
      u.card("Cap Pos"),
      "before",
    );
    await expect
      .poll(() => cardTitles(page))
      .toEqual(["Platform at Dusk", "Cap Pos"]);
    await u.card("Platform at Dusk").focus();
    await page.keyboard.press("Alt+ArrowRight");
    await expect
      .poll(() => cardTitles(page))
      .toEqual(["Cap Pos", "Platform at Dusk"]);
    await expect(u.card("Platform at Dusk")).toBeFocused();
    const saves = await callsSince(page, "collection_save", mark);
    expect(
      saves.map(
        (s) => (s.args as { collection: { items: string[] } }).collection.items,
      ),
    ).toEqual([
      [ids[1], ids[0]],
      [ids[0], ids[1]],
    ]);
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain(
      "node_move",
    );
  });

  test("membership: Add to collection ▸ from the binder and the card menu; Remove from collection", async ({
    page,
  }) => {
    const u = await withCollections(page);
    const lanterns = (await mock.findId(page, "Lanterns on the Water"))!;
    await openRowMenu(page, "Lanterns on the Water");
    await page.getByRole("menuitem", { name: "Add to collection" }).click();
    const item = page.getByRole("menuitemcheckbox", { name: NEEDS.name });
    await expect(item).toHaveAttribute("aria-checked", "false");
    await expect(
      page.getByRole("menuitemcheckbox", { name: KAI.name }),
    ).toHaveCount(0);
    let mark = await ipcMark(page);
    await item.click();
    let save = await waitForIpc(page, "collection_save", { since: mark });
    expect(
      (save.args as { collection: { items: string[] } }).collection.items.at(
        -1,
      ),
    ).toBe(lanterns);
    await expect(item).toHaveAttribute("aria-checked", "true");
    await closeMenus(page);

    await u.collectionRow(NEEDS.name).click();
    await expect.poll(() => cardTitles(page)).toEqual([
      "Cap Pos",
      "Platform at Dusk",
      "Lanterns on the Water",
    ]);
    await openCardMenu(page, "Cap Pos");
    mark = await ipcMark(page);
    await page
      .getByRole("menuitem", { name: "Remove from collection" })
      .click();
    save = await waitForIpc(page, "collection_save", { since: mark });
    await expect
      .poll(() => cardTitles(page))
      .toEqual(["Platform at Dusk", "Lanterns on the Water"]);

    await page.keyboard.press("Control+1");
    await openScene(page, "Cap Pos");
    await page.keyboard.press("Control+2");
    await openCardMenu(page, "Cap Pos");
    await page.getByRole("menuitem", { name: "Add to collection" }).click();
    mark = await ipcMark(page);
    await page.getByRole("menuitemcheckbox", { name: NEEDS.name }).click();
    save = await waitForIpc(page, "collection_save", { since: mark });
    expect(
      (save.args as { collection: { items: string[] } }).collection.items,
    ).toHaveLength(3);
    await closeMenus(page);
  });

  test("a trashed doc leaves the board and comes back on restore (DoD 18)", async ({
    page,
  }) => {
    const u = await withCollections(page);
    await u.collectionRow(NEEDS.name).click();
    await expect.poll(() => cardTitles(page)).toEqual(["Cap Pos", "Platform at Dusk"]);
    await openRowMenu(page, "Cap Pos");
    await u.menuItem("Move to trash").click();
    await expect.poll(() => cardTitles(page)).toEqual(["Platform at Dusk"]);
    await u.restore("Cap Pos").click();
    await expect
      .poll(() => cardTitles(page))
      .toEqual(["Cap Pos", "Platform at Dusk"]);
    expect(await collectionsFile(page)).toContain(
      `items: [${(await mock.findId(page, "Cap Pos"))!}, `,
    );
  });
});

test.describe("smart collections (DoD 16–18)", () => {
  test("a smart board is in binder order, no reordering, with Edit search", async ({
    page,
  }) => {
    const u = await withCollections(page);
    await u.collectionRow(KAI.name).click();
    await expect(u.corkboard).toHaveAttribute(
      "data-scope",
      `collection:${KAI.id}`,
    );
    await expect.poll(() => cardTitles(page)).toEqual(["Cap Pos", "Kai Returns"]);
    await expect(u.boardEditSearch).toBeVisible();
    const mark = await ipcMark(page);
    await u.card("Kai Returns").focus();
    await page.keyboard.press("Alt+ArrowLeft");
    await cardDrag(page, u.card("Kai Returns"), u.card("Cap Pos"), "before");
    await page.waitForTimeout(300);
    await expect.poll(() => cardTitles(page)).toEqual(["Cap Pos", "Kai Returns"]);
    const cmds = (await appCalls(page, mark)).map((c) => c.cmd);
    expect(cmds).not.toContain("node_move");
    expect(cmds).not.toContain("collection_save");
    await u.boardEditSearch.click();
    await expect(u.collectionEditor).toBeVisible();
    await expect(u.ce.name).toHaveValue(KAI.name);
  });

  test("the smart editor: live count, inline regex error, save → the board lists the expected scenes", async ({
    page,
    guard,
  }) => {
    guard.allow(/collection_preview rejected: .*"kind":"invalid"/);
    const u = await withCollections(page);
    await u.collectionNewSmart.click();
    await expect(u.collectionEditor).toBeVisible();
    await expect(u.collectionEditor).toHaveAttribute("role", "dialog");
    const count = async () => digits(await u.ce.count.textContent());
    await u.ce.name.fill("Draf");
    await u.ce.status("draft").check();
    await expect.poll(count).toBe(2);
    await expect(u.ce.count).toContainText("scenes");
    await u.ce.text.fill("lantern");
    await expect.poll(count).toBe(1);
    await u.ce.text.fill("lentera|lantern");
    await expect.poll(count).toBe(0);
    await u.ce.regex.check();
    await expect.poll(count).toBe(2);
    await u.ce.text.fill("(");
    await expect(u.ce.error).toBeVisible();
    await expect(u.ce.error).not.toContainText("Unterminated");
    await expect(u.ce.count).toHaveText("— scenes");
    await u.ce.text.fill("");
    await expect(u.ce.error).toBeHidden();
    await expect.poll(count).toBe(2);
    await u.ce.fieldAdd.click();
    await pickOption(page, u.ce.fieldKey(0), "meta.pov");
    await u.ce.fieldValue(0).fill("Kai");
    await expect.poll(count).toBe(1);
    const mark = await ipcMark(page);
    await u.ce.save.click();
    const save = await waitForIpc(page, "collection_save", { since: mark });
    const saved = (save.args as { collection: { query: unknown } }).collection;
    expect(saved).toMatchObject({
      name: "Draf",
      kind: "smart",
      query: { filters: { status: ["draft"], "meta.pov": ["Kai"] } },
    });
    await expect(u.collectionEditor).toBeHidden();
    await expect(u.collectionRow("Draf")).toBeVisible();
    await u.collectionRow("Draf").click();
    await expect.poll(() => cardTitles(page)).toEqual(["Cap Pos"]);
    const previews = await callsSince(page, "collection_preview");
    expect(previews.length).toBeGreaterThan(0);
    expect(previews.length).toBeLessThan(15);
  });

  test("the editor traps focus, closes with Esc and returns focus to its opener", async ({
    page,
  }) => {
    const u = await withCollections(page);
    await u.collectionNewSmart.focus();
    await page.keyboard.press("Enter");
    await expect(u.collectionEditor).toBeVisible();
    for (let i = 0; i < 40; i++) {
      await page.keyboard.press("Tab");
      expect(
        await page.evaluate(
          () =>
            !!document.activeElement?.closest(
              '[data-testid="collection-editor"]',
            ),
        ),
      ).toBe(true);
    }
    await page.keyboard.press("Escape");
    await expect(u.collectionEditor).toBeHidden();
    await expect(u.collectionNewSmart).toBeFocused();
    expect(await callsSince(page, "collection_save")).toHaveLength(0);
  });

  test("Tab reaches every control of the editor (DoD 20)", async ({ page }) => {
    const u = await withCollections(page);
    await u.collectionNewSmart.click();
    await u.ce.fieldAdd.click();
    await u.ce.name.focus();
    const seen = new Set<string>();
    for (let i = 0; i < 40; i++) {
      seen.add(
        await page.evaluate(() => {
          const el = document.activeElement as HTMLElement;
          return (
            el.closest("[data-testid]")?.getAttribute("data-testid") ??
            el.tagName
          );
        }),
      );
      await page.keyboard.press("Tab");
    }
    for (const want of [
      "collection-editor-name",
      "collection-editor-text",
      "collection-editor-regex",
      "collection-editor-case",
      "collection-editor-scope",
      "collection-editor-status",
      "collection-editor-label",
      "collection-editor-keywords",
      "collection-editor-field-key",
      "collection-editor-field-value",
      "collection-editor-field-add",
      "collection-editor-save",
      "collection-editor-cancel",
    ]) {
      expect([...seen], want).toContain(want);
    }
  });

  test("freshness: an external edit (tree_changed) and our own metadata edit re-evaluate the board", async ({
    page,
  }) => {
    const u = await withCollections(page);
    await u.collectionRow(KAI.name).click();
    await expect.poll(() => cardTitles(page)).toEqual(["Cap Pos", "Kai Returns"]);
    const lanterns = (await mock.findId(page, "Lanterns on the Water"))!;
    await mock.externalMetaEdit(page, lanterns, { meta: { pov: "Kai" } });
    await expect
      .poll(() => cardTitles(page))
      .toEqual(["Lanterns on the Water", "Cap Pos", "Kai Returns"]);

    await mock.externalCollectionsEdit(
      page,
      "- { id: drafts00, name: Drafts, kind: smart, query: { filters: { status: [draft] } } }\n",
    );
    await u.collectionRow("Drafts").click();
    await expect
      .poll(() => cardTitles(page))
      .toEqual(["Lanterns on the Water", "Cap Pos"]);
    await openCardMenu(page, "Cap Pos");
    await u.cardMenuList.getByRole("menuitem", { name: "Status" }).click();
    await page.getByRole("menuitemradio", { name: "Done" }).click();
    await expect
      .poll(() => cardTitles(page))
      .toEqual(["Lanterns on the Water"]);
  });

  test("an external collections.yaml edit updates the list (COLLECTIONS_CHANGED)", async ({
    page,
  }) => {
    const u = await withCollections(page);
    await mock.externalCollectionsEdit(
      page,
      "- { id: fromphon, name: Dari ponsel, kind: smart, query: { filters: { status: [done] } } }\n",
    );
    await expect(u.collectionRows).toHaveCount(1);
    await u.collectionRow("Dari ponsel").click();
    await expect.poll(() => cardTitles(page)).toEqual(["Platform at Dusk"]);
    await mock.externalCollectionsEdit(page, null);
    await expect(u.collectionRows).toHaveCount(0);
  });
});

test.describe("smart collections: review fixes", () => {
  test("the live count is debounced: one collection_preview for a burst of keys, with the last query", async ({
    page,
  }) => {
    const u = await withCollections(page);
    await u.collectionNewSmart.click();
    await expect(u.ce.count).toContainText("scenes");
    expect(await timers.flush(page, "collections.preview")).toBeLessThanOrEqual(1);
    await expect(u.ce.count).toContainText("scenes");
    await timers.hold(page, "collections.preview");
    const mark = await ipcMark(page);
    await u.ce.text.pressSequentially("lantern", { delay: 40 });
    expect(await timers.pending(page, "collections.preview")).toBe(1);
    expect(await callsSince(page, "collection_preview", mark)).toHaveLength(0);
    expect(await timers.flush(page, "collections.preview")).toBe(1);
    await expect
      .poll(async () => (await callsSince(page, "collection_preview", mark)).length)
      .toBe(1);
    expect(await timers.pending(page, "collections.preview")).toBe(0);
    const previews = await callsSince(page, "collection_preview", mark);
    expect(previews).toHaveLength(1);
    expect(previews[0].args).toMatchObject({ query: { text: "lantern" } });
  });

  test("the smart editor is modal: the title bar can't switch views, enter focus or close the project behind it", async ({
    page,
  }) => {
    const u = await withCollections(page);
    await u.collectionNewSmart.click();
    await expect(u.collectionEditor).toBeVisible();
    await u.ce.name.fill("Setengah jadi");
    await u.viewTab("outliner").click({ force: true });
    await page.getByTestId("focus-toggle").click({ force: true });
    await page.getByTestId("project-close").click({ force: true });
    await expect(u.app).toHaveAttribute("data-view", "write");
    await expect(u.app).toHaveAttribute("data-focus", "false");
    await expect(u.collectionEditor).toBeVisible();
    await expect(u.ce.name).toHaveValue("Setengah jadi");
    for (const id of ["view-tabs", "focus-toggle", "project-close", "settings-open"])
      expect(
        await page.getByTestId(id).evaluate((el) => !!el.closest("[inert]")),
        id,
      ).toBe(true);
  });

  test("a stored search that no longer runs shows a plain error and no stale cards (DoD 18)", async ({
    page,
    guard,
  }) => {
    guard.allow(/collection_eval rejected: .*"kind":"invalid"/);
    const u = await withCollections(page);
    await u.collectionRow(KAI.name).click();
    await expect.poll(() => cardTitles(page)).toEqual(["Cap Pos", "Kai Returns"]);
    await expect(page.getByTestId("board-search-error")).toHaveCount(0);
    await mock.externalCollectionsEdit(
      page,
      `- { id: ${KAI.id}, name: ${KAI.name}, kind: smart, query: { text: "(Kai", regex: true } }\n`,
    );
    await expect(page.getByTestId("board-search-error")).toContainText(
      "isn't a pattern Kalem can read",
    );
    await expect.poll(() => cardTitles(page)).toEqual([]);
    await expect(u.boardEditSearch).toBeVisible();
  });

  test("saving from the editor keeps a filter value that holds a comma whole", async ({
    page,
  }) => {
    const u = await withCollections(page);
    const cap = (await mock.findId(page, "Cap Pos"))!;
    await mock.externalMetaEdit(page, cap, {
      meta: { location: "Jakarta, Indonesia" },
    });
    await mock.externalCollectionsEdit(
      page,
      '- { id: jkt00000, name: Jakarta, kind: smart, query: { filters: { keywords: ["a, b"], meta.location: ["Jakarta, Indonesia"] } } }\n',
    );
    await u.collectionRow("Jakarta").click();
    await expect.poll(() => cardTitles(page)).toEqual([]);
    await u.boardEditSearch.click();
    await u.ce.name.fill("Jakarta saja");
    const mark = await ipcMark(page);
    await u.ce.save.click();
    const save = await waitForIpc(page, "collection_save", { since: mark });
    expect(
      (save.args as { collection: { query: { filters: unknown } } }).collection
        .query.filters,
    ).toEqual({ keywords: ["a, b"], "meta.location": ["Jakarta, Indonesia"] });
    expect(await collectionsFile(page)).toContain(
      'meta.location: ["Jakarta, Indonesia"]',
    );
  });
});

test.describe("M4 #24: the smart filter Mentions", () => {
  async function pickMention(page: Page, title: string, id: string) {
    const picker = ui(page).ceMentions.last();
    await expect(picker).toBeVisible();
    void title;
    await pickOption(page, picker, id);
  }

  test("Mentions with an entry picker: live count, one collections.yaml line, the board, the outliner and freshness on MENTIONS_UPDATED", async ({
    page,
  }) => {
    const u = await withCollections(page);
    await u.collectionNewSmart.click();
    await expect(u.collectionEditor).toBeVisible();
    const count = async () => digits(await u.ce.count.textContent());
    await u.ce.name.fill("Sumi");
    await u.ce.fieldAdd.click();
    await pickOption(page, u.ce.fieldKey(0), "mentions");
    const picker = u.ceMentions.last();
    expect(new Set((await optionsOf(page, picker)).map((o) => o.group)).size).toBe(3);
    await pickMention(page, "Sumi Kisaragi", "sumiksrg");
    await expect.poll(count).toBe(1);
    const before = await collectionsFile(page);
    const mark = await ipcMark(page);
    await u.ce.save.click();
    const save = await waitForIpc(page, "collection_save", { since: mark });
    expect((save.args as { collection: unknown }).collection).toMatchObject({ name: "Sumi", kind: "smart", query: { filters: { mentions: ["sumiksrg"] } } });
    const { removed, added } = diffLines(before, await collectionsFile(page));
    expect(removed).toEqual([]);
    expect(added).toEqual([expect.stringMatching(/^- \{ id: \w+, name: Sumi, kind: smart, query: \{ filters: \{ mentions: \[sumiksrg\] \} \} \}$/)]);
    await u.collectionRow("Sumi").click();
    await expect.poll(() => cardTitles(page)).toEqual(["Toko Alat Tulis Kisaragi"]);
    await page.keyboard.press("Control+3");
    await expect(u.outliner).toBeVisible();
    await expect(u.rows).toHaveCount(1);
    await page.keyboard.press("Control+2");
    const cap = (await mock.findId(page, "Cap Pos"))!;
    await page.evaluate(([id]) => {
      const m = window.__kalemMock!;
      m.externalEdit(id, m.backend.open!.nodes.get(id)!.body + "\nSumi menulis balik.\n");
    }, [cap] as const);
    await expect.poll(() => cardTitles(page), { timeout: 3000 }).toEqual(["Toko Alat Tulis Kisaragi", "Cap Pos"]);
  });

  test("an edit typed in the app adds the scene too (our own write: MENTIONS_UPDATED)", async ({ page }) => {
    const u = await openSample(page);
    const list = (await page.evaluate(() => window.__kalemMock!.backend.handle("collections_list", {}))) as Collection[];
    await mock.externalCollectionsEdit(page, [
      ...list,
      { id: "lanternq", name: "Lantern", kind: "smart", color: "fuji", items: [], query: { text: null, regex: false, case: false, scope: [], filters: { mentions: ["brasslnt"] } } },
    ]);
    await openScene(page, "Platform at Dusk");
    await u.editor.click();
    await page.keyboard.press("Control+End");
    await page.keyboard.type(" The brass lantern swung.");
    await expect(u.saveState).toHaveAttribute("data-state", "saved", { timeout: 6000 });
    await u.spineCollections.click();
    await u.collectionRow("Lantern").click();
    await expect.poll(() => cardTitles(page)).toEqual(["Platform at Dusk", "Cap Pos"]);
  });
});
