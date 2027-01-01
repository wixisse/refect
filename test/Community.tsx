import "./Demo";
import { untracked } from "nsh";
import { actual } from "../src/session";

const now = untracked(actual)!;
const bravo = { index: 42, name: "Bravo Two · oratory1990", group_key: "community" as const, subjective: false, active: false, modified: false, file: "bravo.json", preamp: 0, catalog_id: "p1", chain: false, revision: "0" };
actual.set({ ...now, library: [...now.library, bravo] });
