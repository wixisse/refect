import { expect, open, test } from "nsh/test";

test("the windows title bar draws its own caption keys", async () => {
  const app = await open("./test/ChromeWindows.tsx", { width: 800, height: 560 });
  await app.waitFor("REFECT");
  expect(app.shows("label:Minimize window")).toBe(true);
  expect(app.shows("label:Maximize window")).toBe(true);
  expect(app.shows("label:Close window")).toBe(true);
});

test("the macos title bar draws its own traffic lights", async () => {
  const app = await open("./test/ChromeMac.tsx", { width: 800, height: 560 });
  await app.waitFor("REFECT");
  expect(app.shows("label:Minimize window")).toBe(true);
  expect(app.shows("label:Maximize window")).toBe(true);
  expect(app.shows("label:Close window")).toBe(true);
});
