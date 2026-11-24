import { describe, expect, it } from "vitest";
import { STYLE_KEYS } from "../../src/types";

describe("types", () => {
  it("exports the style keys in the planned order", () => {
    expect(STYLE_KEYS).toEqual(["casual", "elegant", "fun", "professional"]);
  });
});
