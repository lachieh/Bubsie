import { sendMagicLinkEmail, sendPartnerInviteEmail } from "./send";

const sendMail = vi.hoisted(() => vi.fn());
vi.mock(import("nodemailer"), () => ({
  createTransport: vi.fn().mockReturnValue({ sendMail }),
}));
vi.mock(import("../env"), () => ({
  config: {
    webUrl: "https://family.example/",
    smtpFrom: "care@example.test",
    smtpPass: "",
    smtpHost: "localhost",
    smtpPort: 1025,
    smtpUser: "",
    databaseUrl: "",
    jwtSecret: "unused in email tests",
    port: 4000,
    rpName: "Bubsie",
  },
}));

const email = "family@example.test";
const token = "7900d72a-6e5a-44bc-9d74-db5ef0c1bdc2";

describe("email destinations", () => {
  it.each([
    { rune: undefined, path: "/auth/verify" },
    { rune: false, path: "/auth/verify" },
    { rune: true, path: "/rune" },
  ])("returns to $path when rune=$rune", async ({ rune, path }) => {
    const link = `https://family.example${path}?token=${token}`;
    await sendMagicLinkEmail(email, token, rune);
    expect(sendMail).toHaveBeenLastCalledWith(
      expect.objectContaining({
        html: expect.stringContaining(`href="${link}"`),
        text: expect.stringContaining(link),
        to: email,
      })
    );
    await sendPartnerInviteEmail(email, token, "rainfall", rune);
    expect(sendMail).toHaveBeenLastCalledWith(
      expect.objectContaining({
        html: expect.stringContaining(`href="${link}&join=rainfall"`),
        text: expect.stringContaining(`${link}&join=rainfall`),
        to: email,
      })
    );
  });
});
