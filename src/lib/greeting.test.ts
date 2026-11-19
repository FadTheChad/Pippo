import { describe, expect, it } from "vitest";
import { greeting } from "./greeting";

describe("greeting", () => {
  it("follows the local hour, switching at the boundaries", () => {
    expect(greeting(0)).toBe("Still up");
    expect(greeting(4)).toBe("Still up");
    expect(greeting(5)).toBe("Good morning");
    expect(greeting(12)).toBe("Good afternoon");
    expect(greeting(18)).toBe("Good evening");
    expect(greeting(23)).toBe("Good evening");
  });
});
