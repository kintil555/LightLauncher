// Skin state shared by Home and the Skins page (egui kept one `SkinsUi` alive; pages here are remounted).
import { reactive } from "vue";
import { skinImport, skinProfile, skinsList, skinTexture, type SkinProfile, type SkinsSaved } from "../api";
import { app } from "../app";

export const skins = reactive({
  saved: { selected: null, skins: [], imported: [] } as SkinsSaved,
  textures: {} as Record<string, string>,
  profile: null as SkinProfile | null,
  error: "",
});

export async function loadTexture(id: string) {
  if (!skins.textures[id]) {
    // a failed read is not cached, so the next visit retries
    const t = await skinTexture(id).catch(() => "");
    if (t) skins.textures[id] = t;
  }
  return skins.textures[id] ?? "";
}

export async function setSaved(s: SkinsSaved) {
  skins.saved = s;
  await Promise.all(s.skins.map((e) => loadTexture(e.id)));
}

export const loadSkins = async () => setSaved(await skinsList());

export async function importCurrent(uuid: string | null) {
  const p = skins.profile;
  if (!p?.skin) return;
  const cape = p.capes.find((c) => c.active)?.id ?? null;
  await setSaved(await skinImport(app.acc.account?.name ?? "Current skin", p.skin, p.slim, cape, uuid));
}

let run = 0;
/** Fetches the signed-in account's skin and capes; saves the skin as a preset the first time the account is seen. */
export async function syncAccount() {
  const mine = ++run;
  const uuid = app.acc.account?.uuid;
  skins.profile = null;
  skins.error = "";
  try {
    await loadSkins();
    if (!uuid) return;
    const p = await skinProfile();
    if (mine !== run) return; // account changed while loading
    skins.profile = p;
    if (p.skin && !skins.saved.imported.includes(uuid)) await importCurrent(uuid);
  } catch (e) {
    if (mine === run) skins.error = String(e);
  }
}
