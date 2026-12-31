import { createHmac, randomBytes } from "node:crypto";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";

const DAY = 86_400_000;
const WINDOW = 10 * 60_000;
const LIMIT = 50_000;

// Each kind has its own database, event namespace, quotas and ephemeral salt.
export class Store {
  constructor(directory, name) {
    this.db = new DatabaseSync(join(directory, name + ".sqlite"));
    this.db.exec(`
      PRAGMA busy_timeout = 2000;
      PRAGMA secure_delete = ON;
      PRAGMA synchronous = FULL;
      CREATE TABLE IF NOT EXISTS samples (
        seq INTEGER PRIMARY KEY,
        event TEXT NOT NULL UNIQUE,
        expires_day INTEGER NOT NULL,
        payload TEXT NOT NULL
      );
      CREATE INDEX IF NOT EXISTS expiry ON samples(expires_day);
    `);
    this.expire = this.db.prepare("DELETE FROM samples WHERE expires_day <= ?");
    this.insert = this.db.prepare(
      "INSERT INTO samples(event, expires_day, payload) VALUES(?, ?, ?) ON CONFLICT(event) DO NOTHING"
    );
    this.trim = this.db.prepare("DELETE FROM samples WHERE seq <= (SELECT max(seq) FROM samples) - ?");
    this.prune();
  }

  prune(now = Date.now()) {
    // Store a day for expiry, never a per-event timestamp. Round retention down.
    this.expire.run(Math.floor(now / DAY));
    const period = Math.floor(now / WINDOW);
    if (this.period !== period) {
      this.period = period;
      this.key = randomBytes(32);
      this.counts = new Map();
      this.total = 0;
    }
  }

  add(records, source, now = Date.now()) {
    this.prune(now);
    const key = createHmac("sha256", this.key).update(source).digest("hex");
    const next = (this.counts.get(key) ?? 0) + records.length;
    if (next > 120 || this.total + records.length > 4000) return false;

    this.db.exec("BEGIN IMMEDIATE");
    try {
      for (const { id, ...payload } of records) {
        this.insert.run(id, Math.floor(now / DAY) + 90, JSON.stringify(payload));
      }
      this.trim.run(LIMIT);
      this.db.exec("COMMIT");
    } catch (e) {
      if (this.db.isTransaction) this.db.exec("ROLLBACK");
      throw e;
    }
    this.counts.set(key, next);
    this.total += records.length;
    return true;
  }

  close() {
    this.db.close();
  }
}
