import type { Config } from "@/config.gen";

import policy from "./privacy.json";

type Site = Pick<Config, "origin" | "mcpOrigin" | "sourceUrl">;

export const publicPages = ["/", "/privacy", "/account/delete"];

export const searchDescription =
  "Search Bubsie’s public help, privacy policy and account instructions. Use general terms and leave out names, family records and sign-in details.";

export const searchMetadata = (origin = "") => ({
  endpoint: `${origin}/.well-known/search?q={query}`,
  instructions: searchDescription,
  method: "GET",
  documentation:
    "https://developers.cloudflare.com/ai-search/how-to/search-for-agents/",
});

const topics = ({ origin = "", mcpOrigin, sourceUrl }: Site) => [
  {
    title: "Bubsie shared baby tracking",
    url: `${origin}/`,
    text: "Track breast and bottle feeds, sleep, diapers, pumping and notes. Start a timer with one tap and adjust times or amounts later. Caregivers in a family share one timeline, daily totals and growth measurements.",
  },
  {
    title: "Sign in to Bubsie",
    url: `${origin}/auth/login`,
    text: "Use a caregiver email to receive a sign-in link and a six-digit code. Open the link or enter the code in the app. Keep both private.",
  },
  {
    title: "Self-hosting",
    url: sourceUrl ?? `${origin}/#self-host`,
    text: "Bubsie is open source under the MIT license. Run your own server with Docker and PostgreSQL to keep your family’s log in a database you control.",
  },
  ...(mcpOrigin
    ? [
        {
          title: "Connect an agent with MCP",
          url: `${mcpOrigin}/auth.md`,
          text: `Connect a Streamable HTTP client to ${mcpOrigin}/mcp. Public clients can register automatically. In Gemini on the web, add a custom app with that URL and leave the client ID and secret blank. Check the return address before entering your email code on Bubsie. Desktop clients can return to localhost. Agents can also use the OAuth device flow. Choose one child to share recent entries and running timers. Allow logging separately. Only connect agents you trust with family information.`,
        },
      ]
    : []),
  {
    title: "Delete your account",
    url: `${origin}/account/delete`,
    text: "Request a code at your account email. Enter it on the deletion page and confirm to permanently remove your account and the care records you created. The last caregiver to leave also deletes the family and its remaining records.",
  },
  ...policy.sections.map(({ title, paragraphs }) => ({
    title,
    url: `${origin}/privacy`,
    text: paragraphs.join("\n\n"),
  })),
];

const keywords = /[\p{L}\p{N}]+/gu;
const stopWords = new Set([
  "the",
  "how",
  "can",
  "for",
  "and",
  "who",
  "what",
  "with",
  "bubsie",
  "your",
]);

export const searchPublicPages = (site: Site, query: string) => {
  const words = new Set(
    (query.toLowerCase().match(keywords) ?? []).filter(
      (word) => word.length > 2 && !stopWords.has(word)
    )
  );
  return topics(site)
    .map((topic) => {
      const title = topic.title.toLowerCase();
      const body = topic.text.toLowerCase();
      let score = 0;
      for (const word of words) {
        if (title.includes(word)) score += 3;
        if (body.includes(word)) score += 1;
      }
      return { topic, score };
    })
    .filter(({ score }) => !words.size || score > 0)
    .toSorted((a, b) => b.score - a.score)
    .slice(0, 5)
    .map(({ topic }) => topic);
};

const asMarkdown = ({ title, url, text }: ReturnType<typeof topics>[number]) =>
  `## [${title}](${url})\n\n${text}`;

export const searchMarkdown = (site: Site, query: string) => {
  const results = searchPublicPages(site, query);
  const body =
    results.map(asMarkdown).join("\n\n") || "No matching public pages.";
  return `# Search results\n\n${body}\n`;
};

export const pageMarkdown = (site: Site, path: string) => {
  const { origin = "" } = site;
  const metadata = Object.entries(searchMetadata(origin))
    .map(([name, value]) => `  ${name}: ${JSON.stringify(value)}`)
    .join("\n");
  const pages = topics(site);
  const sections = [`---\nagent:\n${metadata}\n---`];
  if (path === "/privacy") {
    sections.push(
      "# Bubsie privacy policy",
      `Last updated ${policy.updated}`,
      policy.intro,
      ...policy.sections.map(
        ({ title, paragraphs }) => `## ${title}\n\n${paragraphs.join("\n\n")}`
      ),
      `Contact [Bubsie support](mailto:${policy.contact}).`
    );
  } else if (path === "/account/delete") {
    sections.push(
      "# Delete your Bubsie account",
      ...pages
        .filter((t) => t.url === `${origin}/account/delete`)
        .map(asMarkdown),
      "Requesting a code leaves your account active. Only confirm deletion yourself. Never share a deletion code with an agent."
    );
  } else {
    sections.push(
      "# Bubsie",
      ...pages.filter((t) => t.url !== `${origin}/privacy`).map(asMarkdown)
    );
  }
  sections.push(
    `[Privacy policy](${origin}/privacy) · [Delete account](${origin}/account/delete)`
  );
  return `${sections.join("\n\n")}\n`;
};
