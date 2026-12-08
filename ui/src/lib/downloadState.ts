// Shared download list: Downloads.vue (header popup) and Toasts.vue (corner notifications) read the same state.
import { reactive } from "vue";
import { downloads, type Download } from "../api";

export const dl = reactive({ list: [] as Download[] });

export async function refreshDownloads() {
  dl.list = await downloads().catch(() => dl.list);
}

export const dlFailed = (d: Download) => (typeof d.status === "object" ? d.status.failed : "");
export const dlPct = (d: Download) => (d.status === "done" ? 100 : d.total > 0 ? Math.min(100, (d.done / d.total) * 100) : 0);
