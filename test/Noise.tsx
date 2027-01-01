import "./Demo";
import { untracked } from "nsh";
import { actual } from "../src/session";

const now = untracked(actual)!;
actual.set({
  ...now,
  noise_control: { device: "WH-1000XM5", family: "Sony", mode: "anc", modes: ["off", "anc", "transparency"] },
});