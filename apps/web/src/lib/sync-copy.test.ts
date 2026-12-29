import { syncMessage } from "./sync-copy";

const calm = { failed: 0, online: true, queued: 0, unstored: 0 };

describe("sync pill", () => {
  it("says nothing when everything is saved", () => {
    expect(syncMessage(calm)).toBeNull();
  });

  it("warns that entries are not stored before promising to save them", () => {
    expect(
      syncMessage({ ...calm, online: false, queued: 2, unstored: 2 })
    ).toStrictEqual({
      canRetry: false,
      text: "2 entries not stored on this device. Keep Bubsie open",
    });
  });

  it("offers retry for failures", () => {
    expect(syncMessage({ ...calm, failed: 1 })).toStrictEqual({
      canRetry: true,
      text: "Couldn't save 1 entry",
    });
  });

  it("keeps retry available if another entry failed", () => {
    expect(
      syncMessage(
        { ...calm, failed: 1, queued: 1 },
        { canChoose: true, count: 1 }
      )
    ).toStrictEqual({
      canRetry: true,
      text: "Couldn't save 1 entry",
    });
  });

  it("directs unassigned entries to Settings without promising an automatic retry", () => {
    const needsChild = { ...calm, queued: 1 };
    expect(
      syncMessage(needsChild, { canChoose: true, count: 1 })
    ).toStrictEqual({
      canRetry: false,
      text: "Choose a child in Settings to save 1 entry",
    });
    expect(syncMessage(needsChild, { canChoose: false, count: 1 })?.text).toBe(
      "1 entry needs a child"
    );
    expect(
      syncMessage(
        { ...calm, online: false, queued: 2 },
        { canChoose: true, count: 2 }
      )?.text
    ).toBe("2 entries need a child");
    expect(
      syncMessage({ ...needsChild, unstored: 1 }, { canChoose: true, count: 1 })
        ?.text
    ).toContain("not stored");
  });
});
