import { Fragment, useMemo, type ReactNode } from "react";
import Prism from "prismjs/components/prism-core";
import "prismjs/components/prism-bash";

function renderTokens(tokens: string | Prism.Token | (string | Prism.Token)[]): ReactNode {
  if (typeof tokens === "string") return tokens;
  if (Array.isArray(tokens)) return tokens.map((token, index) => <Fragment key={index}>{renderTokens(token)}</Fragment>);
  const aliases = Array.isArray(tokens.alias) ? tokens.alias : tokens.alias ? [tokens.alias] : [];
  return <span className={["token", tokens.type, ...aliases].join(" ")}>{renderTokens(tokens.content)}</span>;
}

/** Token nodes stay escaped React text, including shell strings containing HTML. */
export function HomaiBashCode({ source }: { source: string }) {
  const tokens = useMemo(() => Prism.tokenize(source, Prism.languages.bash), [source]);
  return <code dir="ltr" className="homai-bash language-bash">{renderTokens(tokens)}</code>;
}
