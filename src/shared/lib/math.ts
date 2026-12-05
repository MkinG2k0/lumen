export function evaluateExpression(input: string): number | null {
  const src = input.replace(/\s+/g, "");
  if (!src || !/^[\d.+\-*/^()%]+$/.test(src)) return null;
  if (!/[+\-*/^%]/.test(src.slice(1))) return null;
  let index = 0;

  const peek = () => src[index] ?? "";

  const parseExpr = (): number => {
    let value = parseTerm();
    while (peek() === "+" || peek() === "-") {
      const op = src[index];
      index += 1;
      const right = parseTerm();
      value = op === "+" ? value + right : value - right;
    }
    return value;
  };

  const parseTerm = (): number => {
    let value = parsePow();
    while (peek() === "*" || peek() === "/") {
      const op = src[index];
      index += 1;
      const right = parsePow();
      if (op === "/" && right === 0) throw new Error("zero");
      value = op === "*" ? value * right : value / right;
    }
    return value;
  };

  const parsePow = (): number => {
    const value = parseUnary();
    if (peek() === "^") {
      index += 1;
      return value ** parsePow();
    }
    return value;
  };

  const parseUnary = (): number => {
    if (peek() === "+") {
      index += 1;
      return parseUnary();
    }
    if (peek() === "-") {
      index += 1;
      return -parseUnary();
    }
    return parsePrimary();
  };

  const applyPercent = (value: number) => {
    if (peek() === "%") {
      index += 1;
      return value / 100;
    }
    return value;
  };

  const parsePrimary = (): number => {
    if (peek() === "(") {
      index += 1;
      const value = parseExpr();
      if (peek() !== ")") throw new Error("paren");
      index += 1;
      return applyPercent(value);
    }
    const start = index;
    if (peek() === ".") index += 1;
    while (/[\d.]/.test(peek())) index += 1;
    if (start === index) throw new Error("num");
    const value = Number(src.slice(start, index));
    if (Number.isNaN(value)) throw new Error("num");
    return applyPercent(value);
  };

  try {
    const value = parseExpr();
    if (index !== src.length || !Number.isFinite(value)) return null;
    return Math.round(value * 1e6) / 1e6;
  } catch {
    return null;
  }
}
