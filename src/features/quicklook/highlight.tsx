import { Fragment, type ReactNode } from "react";

/**
 * Small dependency-free syntax highlighters for structured text previews.
 * Every token is plain React text, so no HTML is injected.
 */

function token(className: string, text: string, key: number): ReactNode {
  return (
    <span key={key} className={`ql-tok ql-tok--${className}`}>
      {text}
    </span>
  );
}

function highlightJson(text: string): ReactNode[] {
  const pattern =
    /("(?:\\.|[^"\\])*")(\s*:)?|\b(true|false|null)\b|(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)/g;
  const nodes: ReactNode[] = [];
  let last = 0;
  let key = 0;
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(text)) !== null) {
    if (match.index > last) {
      nodes.push(text.slice(last, match.index));
    }
    if (match[1]) {
      if (match[2]) {
        nodes.push(token("key", match[1], key++));
        nodes.push(token("punct", match[2], key++));
      } else {
        nodes.push(token("string", match[1], key++));
      }
    } else if (match[3]) {
      nodes.push(token("literal", match[3], key++));
    } else if (match[4]) {
      nodes.push(token("number", match[4], key++));
    }
    last = match.index + match[0].length;
  }
  if (last < text.length) {
    nodes.push(text.slice(last));
  }
  return nodes;
}

function highlightXml(text: string): ReactNode[] {
  const tagPattern = /<!--[\s\S]*?-->|<\/?[\w:.-]+(?:\s+[^<>]*?)?\/?>|[^<]+/g;
  const attrPattern = /([\w:.-]+)(\s*=\s*)("[^"]*"|'[^']*')/g;
  const nodes: ReactNode[] = [];
  let key = 0;
  let match: RegExpExecArray | null;
  while ((match = tagPattern.exec(text)) !== null) {
    const value = match[0];
    if (value.startsWith("<!--")) {
      nodes.push(token("comment", value, key++));
    } else if (value.startsWith("<")) {
      const nameMatch = /^<\/?[\w:.-]+/.exec(value);
      const name = nameMatch ? nameMatch[0] : "";
      nodes.push(token("tag", name, key++));
      const rest = value.slice(name.length);
      let last = 0;
      let attr: RegExpExecArray | null;
      attrPattern.lastIndex = 0;
      while ((attr = attrPattern.exec(rest)) !== null) {
        if (attr.index > last) {
          nodes.push(rest.slice(last, attr.index));
        }
        nodes.push(token("attr", attr[1], key++));
        nodes.push(attr[2]);
        nodes.push(token("string", attr[3], key++));
        last = attr.index + attr[0].length;
      }
      if (last < rest.length) {
        nodes.push(rest.slice(last));
      }
    } else {
      nodes.push(value);
    }
  }
  return nodes;
}

function highlightYaml(text: string): ReactNode[] {
  return text.split("\n").map((line, index) => {
    const newline = index < text.split("\n").length - 1 ? "\n" : "";
    const keyMatch = /^(\s*(?:-\s+)?)([A-Za-z0-9_.-]+)(\s*:)(.*)$/.exec(line);
    if (keyMatch) {
      return (
        <Fragment key={index}>
          {keyMatch[1]}
          {token("key", keyMatch[2], index * 10 + 1)}
          {token("punct", keyMatch[3], index * 10 + 2)}
          {colorValue(keyMatch[4], index)}
          {newline}
        </Fragment>
      );
    }
    if (/^\s*#/.test(line)) {
      return (
        <Fragment key={index}>
          {token("comment", line, index * 10)}
          {newline}
        </Fragment>
      );
    }
    return (
      <Fragment key={index}>
        {line}
        {newline}
      </Fragment>
    );
  });
}

function colorValue(value: string, index: number): ReactNode {
  if (/^\s*(true|false|null|~)\s*$/i.test(value)) {
    return token("literal", value, index * 10 + 3);
  }
  if (/^\s*-?\d+(?:\.\d+)?\s*$/.test(value)) {
    return token("number", value, index * 10 + 3);
  }
  if (/^\s*["']/.test(value)) {
    return token("string", value, index * 10 + 3);
  }
  return value;
}

function highlightMarkdown(text: string): ReactNode[] {
  const lines = text.split("\n");
  const nodes: ReactNode[] = [];
  let inFence = false;
  lines.forEach((line, index) => {
    const newline = index < lines.length - 1 ? "\n" : "";
    if (/^\s*```/.test(line)) {
      inFence = !inFence;
      nodes.push(
        <Fragment key={index}>
          {token("comment", line, index * 10)}
          {newline}
        </Fragment>,
      );
      return;
    }
    if (inFence) {
      nodes.push(
        <Fragment key={index}>
          {token("string", line, index * 10)}
          {newline}
        </Fragment>,
      );
      return;
    }
    const heading = /^(#{1,6})(\s+)(.*)$/.exec(line);
    if (heading) {
      nodes.push(
        <Fragment key={index}>
          {token("punct", heading[1], index * 10)}
          {heading[2]}
          {token("heading", heading[3], index * 10 + 1)}
          {newline}
        </Fragment>,
      );
      return;
    }
    const list = /^(\s*)([-*+]|\d+\.)(\s+)(.*)$/.exec(line);
    if (list) {
      nodes.push(
        <Fragment key={index}>
          {list[1]}
          {token("punct", list[2], index * 10)}
          {list[3]}
          {token("heading", list[4], index * 10 + 1)}
          {newline}
        </Fragment>,
      );
      return;
    }
    if (/^\s*>/.test(line)) {
      nodes.push(
        <Fragment key={index}>
          {token("comment", line, index * 10)}
          {newline}
        </Fragment>,
      );
      return;
    }
    nodes.push(
      <Fragment key={index}>
        {line}
        {newline}
      </Fragment>,
    );
  });
  return nodes;
}

function highlightCsv(text: string): ReactNode[] {
  const lines = text.split("\n");
  return lines.map((line, index) => {
    const newline = index < lines.length - 1 ? "\n" : "";
    if (index === 0 && line.trim()) {
      return (
        <Fragment key={index}>
          {token("key", line, index)}
          {newline}
        </Fragment>
      );
    }
    return (
      <Fragment key={index}>
        {line}
        {newline}
      </Fragment>
    );
  });
}

function highlightLog(text: string): ReactNode[] {
  const lines = text.split("\n");
  return lines.map((line, index) => {
    const newline = index < lines.length - 1 ? "\n" : "";
    let className = "";
    if (/\b(ERROR|FATAL|FAIL(?:ED|URE)?|EXCEPTION)\b/i.test(line)) {
      className = "error";
    } else if (/\b(WARN(?:ING)?)\b/i.test(line)) {
      className = "warn";
    } else if (/\b(INFO|DEBUG|TRACE)\b/i.test(line)) {
      className = "info";
    }
    return (
      <Fragment key={index}>
        {className ? token(className, line, index) : line}
        {newline}
      </Fragment>
    );
  });
}

export function highlightContent(language: string, content: string): ReactNode {
  switch (language) {
    case "json":
      return highlightJson(content);
    case "xml":
      return highlightXml(content);
    case "yaml":
      return highlightYaml(content);
    case "markdown":
      return highlightMarkdown(content);
    case "csv":
      return highlightCsv(content);
    case "log":
      return highlightLog(content);
    default:
      return content;
  }
}
