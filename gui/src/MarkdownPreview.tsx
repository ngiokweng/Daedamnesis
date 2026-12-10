import Markdown from 'react-markdown';

/** Renders Markdown as escaped React nodes; raw HTML and unsafe link protocols are excluded. */
export function MarkdownPreview({ content }: { content: string }) {
  return <div className="markdown-preview"><Markdown skipHtml components={{
    h1: ({ children }) => <h4>{children}</h4>, h2: ({ children }) => <h5>{children}</h5>,
    h3: ({ children }) => <h6>{children}</h6>, h4: ({ children }) => <h6>{children}</h6>,
    h5: ({ children }) => <h6>{children}</h6>, h6: ({ children }) => <h6>{children}</h6>,
  }}>{content}</Markdown></div>;
}
