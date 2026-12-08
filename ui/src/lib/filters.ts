import type { Filters } from "../api";

export const noFilters = (): Filters => ({ include: [], exclude: [], any: [], client: false, server: false, openSource: false, sort: "relevance" });
