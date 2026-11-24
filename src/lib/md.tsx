import { useEffect, useRef, useState, type ReactNode } from "react";

export type AssetResolver = (name: string) => Promise<string>;

/** Простой предпросмотр Markdown + Obsidian `![[image]]`. */
export function Markdown({
  source,
  resolveAsset,
}: {
  source: string;
  resolveAsset?: AssetResolver;
}) {
  const blocks = splitBlocks(source);
  return (
    <div className="md-body">
      {blocks.map((block, index) => (
        <Block key={index} block={block} resolveAsset={resolveAsset} />
      ))}
    </div>
  );
}

type Embed = {
  name: string;
  width?: number;
  height?: number;
};

type Block =
  | { kind: "heading"; level: number; text: string }
  | { kind: "code"; text: string }
  | { kind: "quote"; lines: string[] }
  | { kind: "list"; ordered: boolean; items: string[] }
  | { kind: "hr" }
  | { kind: "embed"; embed: Embed }
  | { kind: "p"; text: string };

function parseEmbed(raw: string): Embed | null {
  const inner = raw.trim();
  if (!inner) return null;
  const parts = inner.split("|").map((part) => part.trim()).filter(Boolean);
  const name = parts[0];
  if (!name) return null;
  let width: number | undefined;
  let height: number | undefined;
  for (const part of parts.slice(1)) {
    const wh = /^(\d+)\s*[x×]\s*(\d+)$/i.exec(part);
    if (wh) {
      width = Number(wh[1]);
      height = Number(wh[2]);
      continue;
    }
    if (/^\d+$/.test(part)) {
      width = Number(part);
    }
  }
  return { name, width, height };
}

function splitBlocks(source: string): Block[] {
  const lines = source.replace(/\r\n/g, "\n").split("\n");
  const out: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i] ?? "";
    if (line.trim() === "") {
      i += 1;
      continue;
    }
    if (/^```/.test(line)) {
      i += 1;
      const chunk: string[] = [];
      while (i < lines.length && !/^```/.test(lines[i] ?? "")) {
        chunk.push(lines[i] ?? "");
        i += 1;
      }
      if (i < lines.length) i += 1;
      out.push({ kind: "code", text: chunk.join("\n") });
      continue;
    }
    if (/^---+$/.test(line.trim()) || /^\*\*\*+$/.test(line.trim())) {
      out.push({ kind: "hr" });
      i += 1;
      continue;
    }
    const onlyEmbed = /^\s*!\[\[([^\]]+)\]\]\s*$/.exec(line);
    if (onlyEmbed) {
      const embed = parseEmbed(onlyEmbed[1]);
      if (embed) out.push({ kind: "embed", embed });
      i += 1;
      continue;
    }
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    if (heading) {
      out.push({ kind: "heading", level: heading[1].length, text: heading[2] });
      i += 1;
      continue;
    }
    if (/^>\s?/.test(line)) {
      const chunk: string[] = [];
      while (i < lines.length && /^>\s?/.test(lines[i] ?? "")) {
        chunk.push((lines[i] ?? "").replace(/^>\s?/, ""));
        i += 1;
      }
      out.push({ kind: "quote", lines: chunk });
      continue;
    }
    if (/^[-*+]\s+/.test(line) || /^\d+\.\s+/.test(line)) {
      const ordered = /^\d+\.\s+/.test(line);
      const items: string[] = [];
      while (i < lines.length) {
        const current = lines[i] ?? "";
        const match = ordered ? /^\d+\.\s+(.*)$/.exec(current) : /^[-*+]\s+(.*)$/.exec(current);
        if (!match) break;
        items.push(match[1]);
        i += 1;
      }
      out.push({ kind: "list", ordered, items });
      continue;
    }
    const chunk: string[] = [];
    while (i < lines.length) {
      const current = lines[i] ?? "";
      if (
        current.trim() === "" ||
        /^```/.test(current) ||
        /^#{1,6}\s+/.test(current) ||
        /^>\s?/.test(current) ||
        /^[-*+]\s+/.test(current) ||
        /^\d+\.\s+/.test(current) ||
        /^---+$/.test(current.trim()) ||
        /^\s*!\[\[([^\]]+)\]\]\s*$/.test(current)
      ) {
        break;
      }
      chunk.push(current);
      i += 1;
    }
    out.push({ kind: "p", text: chunk.join("\n") });
  }
  return out;
}

function Block({
  block,
  resolveAsset,
}: {
  block: Block;
  resolveAsset?: AssetResolver;
}) {
  if (block.kind === "heading") {
    const text = inline(block.text, resolveAsset);
    if (block.level <= 1) return <h1 className="md-h1">{text}</h1>;
    if (block.level === 2) return <h2 className="md-h2">{text}</h2>;
    if (block.level === 3) return <h3 className="md-h3">{text}</h3>;
    return <h4 className="md-h4">{text}</h4>;
  }
  if (block.kind === "code") {
    return <pre className="md-code">{block.text}</pre>;
  }
  if (block.kind === "quote") {
    return (
      <blockquote className="md-quote">
        {block.lines.map((line, index) => (
          <p key={index}>{inline(line, resolveAsset)}</p>
        ))}
      </blockquote>
    );
  }
  if (block.kind === "list") {
    const Tag = block.ordered ? "ol" : "ul";
    return (
      <Tag className="md-list">
        {block.items.map((item, index) => (
          <li key={index}>{inline(item, resolveAsset)}</li>
        ))}
      </Tag>
    );
  }
  if (block.kind === "hr") return <hr className="md-hr" />;
  if (block.kind === "embed") {
    return <VaultImage embed={block.embed} resolveAsset={resolveAsset} />;
  }
  return <p className="md-p">{inline(block.text, resolveAsset)}</p>;
}

function VaultImage({
  embed,
  resolveAsset,
}: {
  embed: Embed;
  resolveAsset?: AssetResolver;
}) {
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const resolveRef = useRef(resolveAsset);
  resolveRef.current = resolveAsset;

  useEffect(() => {
    let alive = true;
    setSrc(null);
    setFailed(false);
    const resolve = resolveRef.current;
    if (!resolve) {
      setFailed(true);
      return;
    }
    void resolve(embed.name)
      .then((url) => {
        if (alive) setSrc(url);
      })
      .catch(() => {
        if (alive) setFailed(true);
      });
    return () => {
      alive = false;
    };
  }, [embed.name]);

  if (failed) {
    return <p className="md-missing">[{embed.name}]</p>;
  }
  if (!src) {
    return <p className="md-missing">…</p>;
  }
  return (
    <img
      className="md-img"
      src={src}
      alt={embed.name}
      style={{
        width: embed.width ? `${embed.width}px` : undefined,
        height: embed.height ? `${embed.height}px` : undefined,
        maxWidth: "100%",
      }}
      draggable={false}
    />
  );
}

function inline(text: string, resolveAsset?: AssetResolver): ReactNode[] {
  const nodes: ReactNode[] = [];
  const re =
    /(!\[\[[^\]]+\]\]|!\[[^\]]*\]\([^)]+\)|`[^`]+`|\*\*[^*]+\*\*|__[^_]+__|\*[^*]+\*|_[^_]+_|\[[^\]]+\]\([^)]+\))/g;
  let last = 0;
  let match: RegExpExecArray | null;
  let key = 0;
  while ((match = re.exec(text)) != null) {
    if (match.index > last) {
      nodes.push(text.slice(last, match.index));
    }
    const token = match[0];
    if (token.startsWith("![[")) {
      const inner = token.slice(3, -2);
      const embed = parseEmbed(inner);
      if (embed) {
        nodes.push(<VaultImage key={key++} embed={embed} resolveAsset={resolveAsset} />);
      } else {
        nodes.push(token);
      }
    } else if (token.startsWith("![")) {
      const mdImg = /^!\[([^\]]*)\]\(([^)]+)\)$/.exec(token);
      if (mdImg) {
        const embed = parseEmbed(mdImg[2]);
        nodes.push(
          <VaultImage
            key={key++}
            embed={embed ?? { name: mdImg[2] }}
            resolveAsset={resolveAsset}
          />,
        );
      } else {
        nodes.push(token);
      }
    } else if (token.startsWith("`")) {
      nodes.push(
        <code key={key++} className="md-inline-code">
          {token.slice(1, -1)}
        </code>,
      );
    } else if (token.startsWith("**") || token.startsWith("__")) {
      nodes.push(<strong key={key++}>{token.slice(2, -2)}</strong>);
    } else if (token.startsWith("*") || token.startsWith("_")) {
      nodes.push(<em key={key++}>{token.slice(1, -1)}</em>);
    } else if (token.startsWith("[")) {
      const link = /^\[([^\]]+)\]\(([^)]+)\)$/.exec(token);
      if (link) {
        nodes.push(
          <span key={key++} className="md-link" title={link[2]}>
            {link[1]}
          </span>,
        );
      } else {
        nodes.push(token);
      }
    } else {
      nodes.push(token);
    }
    last = match.index + token.length;
  }
  if (last < text.length) nodes.push(text.slice(last));
  return nodes;
}
