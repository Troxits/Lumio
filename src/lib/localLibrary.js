import { titleAliases, uniqueTitles } from "./libraryIdentity.js";

// Compatibility with snapshots and pre-IndexedDB records from earlier releases.
const STATUSES = ["planned", "watching", "completed", "dropped", "on_hold"];
function readLegacy(key) {
  const value = localStorage.getItem(key);
  return value == null ? null : JSON.parse(value);
}

const DB_NAME = "lumio-library";
const DB_STORE = "snapshots";
const DB_KEY = "library";
const SCHEMA_VERSION = 1;
let initialization;

function asObject(value, label) {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    throw new Error(label + ": ожидался объект.");
  }
  return value;
}

function string(value) {
  return typeof value === "string" || typeof value === "number" ? String(value).trim() : "";
}

function nonnegativeInteger(value) {
  const number = Number(value);
  return Number.isSafeInteger(number) && number >= 0 ? number : 0;
}

function normalizeTags(tags) {
  return Array.isArray(tags) ? [...new Set(tags.map((tag) => string(tag).toLowerCase()).filter(Boolean))] : [];
}

function normalizeRecord(fields, fallbackId) {
  asObject(fields, "Запись библиотеки");
  const id = string(fields.id) || fallbackId;
  if (!id) throw new Error("У записи библиотеки отсутствует ID.");
  const rating = fields.user_rating != null && fields.user_rating !== "" ? Number(fields.user_rating) : NaN;
  return {
    id,
    type: string(fields.type) || "anime",
    title: string(fields.title),
    poster_url: string(fields.poster_url) || string(fields.poster) || string(fields.image) || string(fields.coverUrl),
    status: STATUSES.includes(fields.status) ? fields.status : "planned",
    user_rating: Number.isFinite(rating) ? rating : null,
    description: typeof fields.description === "string" ? fields.description : null,
    tags: normalizeTags(fields.tags),
    ai_summary: string(fields.ai_summary),
    watched_episodes: Array.isArray(fields.watched_episodes)
      ? [...new Set(fields.watched_episodes.map(nonnegativeInteger).filter(Boolean))].sort((a, b) => a - b)
      : [],
    total_episodes: nonnegativeInteger(fields.total_episodes ?? fields.episodes),
    episodes_aired: nonnegativeInteger(fields.episodes_aired),
    updated_at: nonnegativeInteger(fields.updated_at) || Date.now(),
    imdb_id: string(fields.imdb_id),
    kinopoisk_id: string(fields.kinopoisk_id),
    shikimori_id: [...titleAliases({ ...fields, id })].find((key) => key.startsWith("shiki:"))?.slice(6) || "",
    tmdb_id: string(fields.tmdb_id),
    romaji: string(fields.romaji),
    kind: string(fields.kind),
    score: string(fields.score),
    status_shiki: fields.status_shiki ?? null,
    next_episode_at: fields.next_episode_at ?? null,
    franchise: fields.franchise ?? null,
  };
}

function normalizeRecords(records, label) {
  if (!Array.isArray(records)) throw new Error(label + ": ожидался список записей.");
  return uniqueTitles(records.map((fields) =>
    normalizeRecord(fields, string(fields?.id) || string(fields?.shikimori_id) || crypto.randomUUID())
  ));
}

function openDatabase() {
  return new Promise((resolve, reject) => {
    if (typeof indexedDB === "undefined") {
      reject(new Error("Локальная библиотека недоступна в этом окне."));
      return;
    }
    let blocked = false;
    const request = indexedDB.open(DB_NAME, SCHEMA_VERSION);
    request.onblocked = () => {
      blocked = true;
      reject(new Error("Закройте другое окно Lumio и повторите открытие библиотеки."));
    };
    request.onupgradeneeded = () => {
      if (blocked) request.transaction.abort();
      else request.result.createObjectStore(DB_STORE);
    };
    request.onerror = () => reject(new Error("Не удалось открыть библиотеку.", { cause: request.error }));
    request.onsuccess = () => {
      if (blocked) request.result.close();
      else resolve(request.result);
    };
  });
}

async function transact(mode, action) {
  const db = await openDatabase();
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(DB_STORE, mode);
      const store = tx.objectStore(DB_STORE);
      const read = store.get(DB_KEY);
      let result;
      let failure;
      tx.oncomplete = () => resolve(result);
      tx.onabort = () => reject(failure || new Error(
        mode === "readwrite" ? "Не удалось сохранить библиотеку. Изменения не записаны." : "Не удалось прочитать библиотеку.",
        { cause: tx.error },
      ));
      read.onsuccess = () => {
        try {
          result = action(read.result, store);
        } catch (error) {
          failure = error;
          tx.abort();
        }
      };
    });
  } finally {
    db.close();
  }
}

function validateSnapshot(snapshot) {
  if (!snapshot || snapshot.schemaVersion !== SCHEMA_VERSION || snapshot.migrationCompleted !== true ||
      !Array.isArray(snapshot.records) || !snapshot.taste || typeof snapshot.taste !== "object") {
    throw new Error("Библиотека повреждена или использует неподдерживаемую версию схемы.");
  }
  return snapshot;
}

async function migrateLibrary() {
  const current = await transact("readonly", (snapshot) => snapshot);
  if (current !== undefined) {
    validateSnapshot(current);
    return;
  }

  let currentRecords;
  let taste;
  let oldRecords;
  try {
    currentRecords = readLegacy("plugin:ai-recommender:records");
    const savedTaste = readLegacy("plugin:ai-recommender:store");
    taste = savedTaste == null ? {} : asObject(savedTaste, "Настройки рекомендаций");
    if (currentRecords == null) {
      oldRecords = readLegacy("plugin:local-db:records");
      if (typeof oldRecords === "string") oldRecords = JSON.parse(oldRecords.replace(/^\uFEFF/, ""));
    }
  } catch (error) {
    throw new Error("Не удалось прочитать данные для миграции библиотеки.", { cause: error });
  }

  let records;
  if (currentRecords != null) {
    // The current library, including an empty one, already supersedes older copies.
    records = normalizeRecords(currentRecords, "Текущая библиотека");
  } else {
    const merged = new Map();
    for (const [id, fields] of Object.entries(asObject(taste.library ?? {}, "Библиотека рекомендаций"))) {
      const record = normalizeRecord(fields, string(fields?.shikimori_id) || id);
      merged.set(record.id, record);
    }
    for (const record of normalizeRecords(oldRecords ?? [], "Локальная библиотека")) {
      const existing = merged.get(record.id);
      merged.set(record.id, existing && existing.updated_at > record.updated_at ? existing : record);
    }
    records = [...merged.values()];
  }

  const snapshot = {
    schemaVersion: SCHEMA_VERSION,
    migrationCompleted: true,
    records,
    taste: {
      calibration_count: nonnegativeInteger(taste.calibration_count),
      tag_weights: asObject(taste.tag_weights ?? {}, "Веса тегов"),
      combo_bans: Array.isArray(taste.combo_bans) ? taste.combo_bans : [],
      ai_cache: asObject(taste.ai_cache ?? {}, "Кэш рекомендаций"),
    },
  };
  await transact("readwrite", (existing, store) => {
    if (existing === undefined) store.add(snapshot, DB_KEY);
    else validateSnapshot(existing);
  });
}

function ensureLibrary() {
  initialization ??= migrateLibrary().catch((error) => {
    initialization = undefined;
    throw error;
  });
  return initialization;
}

async function readLibrary() {
  await ensureLibrary();
  return transact("readonly", (value) => {
    const snapshot = validateSnapshot(value);
    return { ...snapshot, records: uniqueTitles(snapshot.records) };
  });
}

async function changeLibrary(change) {
  await ensureLibrary();
  return transact("readwrite", (value, store) => {
    const snapshot = validateSnapshot(value);
    snapshot.records = uniqueTitles(snapshot.records);
    const result = change(snapshot);
    snapshot.records = uniqueTitles(snapshot.records);
    store.put(snapshot, DB_KEY);
    return result;
  });
}

function putRecord(records, fields) {
  asObject(fields, "Запись библиотеки");
  const id = string(fields.id);
  const keys = titleAliases(fields);
  const index = records.findIndex((record) => [...titleAliases(record)].some((key) => keys.has(key)));
  const previous = records[index];
  const record = normalizeRecord({
    ...previous,
    ...fields,
    id: previous?.id || id || crypto.randomUUID(),
    updated_at: Math.max(Date.now(), Number(previous?.updated_at || 0) + 1),
  });
  if (previous) records[index] = record;
  else records.push(record);
  return record;
}

async function loadRecords() {
  return (await readLibrary()).records;
}

async function upsertRecord(fields) {
  return changeLibrary(({ records }) => putRecord(records, fields));
}

async function removeRecord(id) {
  return changeLibrary((snapshot) => {
    const before = snapshot.records.length;
    snapshot.records = snapshot.records.filter((record) => record.id !== String(id));
    return snapshot.records.length !== before;
  });
}

async function bulkUpdate(ids, changes, remove = false) {
  const selected = new Set(ids.map(String));
  return changeLibrary((snapshot) => {
    if (remove) {
      const before = snapshot.records.length;
      snapshot.records = snapshot.records.filter((record) => !selected.has(record.id));
      return before - snapshot.records.length;
    }
    let count = 0;
    snapshot.records = snapshot.records.map((record) => {
      if (!selected.has(record.id)) return record;
      count++;
      return normalizeRecord({ ...record, ...changes, id: record.id, updated_at: Math.max(Date.now(), Number(record.updated_at || 0) + 1) });
    });
    return count;
  });
}

async function getFilteredRecords(filter = {}) {
  const records = await loadRecords();
  const search = string(filter?.search).toLowerCase();
  const tags = normalizeTags(filter?.tags);
  return records.filter((record) =>
    (!filter?.type || record.type === filter.type) &&
    (!filter?.status || record.status === filter.status) &&
    (!tags.length || tags.some((tag) => record.tags.includes(tag))) &&
    (!search || record.title.toLowerCase().includes(search))
  );
}

async function importRecords(text) {
  let value;
  try {
    value = JSON.parse(text.replace(/^\uFEFF/, ""));
  } catch (_) {
    throw new Error("Файл не является корректным JSON.");
  }
  if (value?.schemaVersion != null && value.schemaVersion !== SCHEMA_VERSION) {
    throw new Error("Версия файла библиотеки не поддерживается.");
  }
  const raw = Array.isArray(value) ? value : value?.records;
  if (!Array.isArray(raw)) throw new Error("Файл библиотеки: ожидался список записей.");
  for (const fields of raw) {
    asObject(fields, "Запись библиотеки");
    if (!string(fields.id) && !string(fields.shikimori_id)) {
      throw new Error("У импортируемой записи отсутствует ID.");
    }
    if (fields.status != null && !STATUSES.includes(fields.status)) {
      throw new Error("Неизвестный статус записи: " + fields.status);
    }
  }
  const incoming = normalizeRecords(raw, "Файл библиотеки");
  return changeLibrary((snapshot) => {
    let added = 0;
    let updated = 0;
    for (const record of incoming) {
      const keys = titleAliases(record);
      const previous = snapshot.records.filter((item) => [...titleAliases(item)].some((key) => keys.has(key)));
      const merged = uniqueTitles([...previous, record]);
      if (!previous.length) added++;
      else if (JSON.stringify(previous) !== JSON.stringify(merged)) updated++;
      else continue;
      snapshot.records = uniqueTitles([...snapshot.records, record]);
    }
    return { added, updated, skipped: raw.length - added - updated, total: snapshot.records.length };
  });
}

async function exportRecords() {
  return JSON.stringify({
    schemaVersion: SCHEMA_VERSION,
    exported_at: new Date().toISOString(),
    records: await loadRecords(),
  }, null, 2);
}

export const localLibrary = {
  list: loadRecords,
  upsert: upsertRecord,
  remove: removeRecord,
  bulkUpdate,
  getFiltered: getFilteredRecords,
  importJson: importRecords,
  exportJson: exportRecords,
};
