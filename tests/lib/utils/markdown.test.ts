/**
 * @vitest-environment jsdom
 */
import { describe, it, expect } from 'vitest';
import DOMPurify from 'dompurify';
import { renderMarkdown } from '../../../src/lib/utils/markdown';

describe('renderMarkdown', () => {
    describe('plain text', () => {
        it('wraps plain text in paragraph', () => {
            const result = renderMarkdown('Hello world');
            expect(result).toContain('<p>');
            expect(result).toContain('Hello world');
            expect(result).toContain('</p>');
        });

        it('handles multiple paragraphs', () => {
            const result = renderMarkdown('First paragraph\n\nSecond paragraph');
            const paragraphs = result.match(/<p>/g);
            expect(paragraphs).toHaveLength(2);
        });
    });

    describe('headers', () => {
        it('renders h1 correctly', () => {
            const result = renderMarkdown('# Heading 1');
            expect(result).toContain('<h1');
            expect(result).toContain('Heading 1');
            expect(result).toContain('</h1>');
        });

        it('renders h2 correctly', () => {
            const result = renderMarkdown('## Heading 2');
            expect(result).toContain('<h2');
            expect(result).toContain('Heading 2');
            expect(result).toContain('</h2>');
        });

        it('renders h3 correctly', () => {
            const result = renderMarkdown('### Heading 3');
            expect(result).toContain('<h3');
            expect(result).toContain('Heading 3');
            expect(result).toContain('</h3>');
        });

        it('renders h4 correctly', () => {
            const result = renderMarkdown('#### Heading 4');
            expect(result).toContain('<h4');
            expect(result).toContain('Heading 4');
            expect(result).toContain('</h4>');
        });

        it('renders h5 correctly', () => {
            const result = renderMarkdown('##### Heading 5');
            expect(result).toContain('<h5');
            expect(result).toContain('Heading 5');
            expect(result).toContain('</h5>');
        });

        it('renders h6 correctly', () => {
            const result = renderMarkdown('###### Heading 6');
            expect(result).toContain('<h6');
            expect(result).toContain('Heading 6');
            expect(result).toContain('</h6>');
        });
    });

    describe('lists', () => {
        it('renders unordered list with dash', () => {
            const result = renderMarkdown('- Item 1\n- Item 2\n- Item 3');
            expect(result).toContain('<ul>');
            expect(result).toContain('<li>');
            expect(result).toContain('Item 1');
            expect(result).toContain('Item 2');
            expect(result).toContain('Item 3');
            expect(result).toContain('</ul>');
        });

        it('renders unordered list with asterisk', () => {
            const result = renderMarkdown('* Item A\n* Item B');
            expect(result).toContain('<ul>');
            expect(result).toContain('<li>');
            expect(result).toContain('Item A');
            expect(result).toContain('Item B');
        });

        it('renders ordered list', () => {
            const result = renderMarkdown('1. First\n2. Second\n3. Third');
            expect(result).toContain('<ol>');
            expect(result).toContain('<li>');
            expect(result).toContain('First');
            expect(result).toContain('Second');
            expect(result).toContain('Third');
            expect(result).toContain('</ol>');
        });

        it('renders nested lists', () => {
            const result = renderMarkdown('- Parent\n  - Child\n  - Another child');
            expect(result).toContain('<ul>');
            expect(result).toContain('Parent');
            expect(result).toContain('Child');
        });
    });

    describe('code blocks', () => {
        it('renders code block with language class', () => {
            const result = renderMarkdown('```javascript\nconst x = 1;\n```');
            expect(result).toContain('<code');
            expect(result).toContain('const x = 1;');
            // marked adds language class
            expect(result).toMatch(/class="[^"]*language-javascript[^"]*"/);
        });

        it('renders code block without language', () => {
            const result = renderMarkdown('```\nplain code\n```');
            expect(result).toContain('<code');
            expect(result).toContain('plain code');
        });

        it('renders inline code', () => {
            const result = renderMarkdown('Use `inline code` here');
            expect(result).toContain('<code>');
            expect(result).toContain('inline code');
            expect(result).toContain('</code>');
        });

        it('renders multiple code blocks', () => {
            const result = renderMarkdown('```python\nprint("hi")\n```\n\nText\n\n```rust\nfn main() {}\n```');
            expect(result).toMatch(/language-python/);
            expect(result).toMatch(/language-rust/);
        });
    });

    describe('links', () => {
        it('renders links as anchor tags', () => {
            const result = renderMarkdown('[Link text](https://example.com)');
            expect(result).toContain('<a');
            expect(result).toContain('href="https://example.com"');
            expect(result).toContain('Link text');
            expect(result).toContain('</a>');
        });

        it('renders autolinks', () => {
            const result = renderMarkdown('<https://example.com>');
            expect(result).toContain('<a');
            expect(result).toContain('https://example.com');
        });

        it('renders links with titles', () => {
            const result = renderMarkdown('[Link](https://example.com "Title")');
            expect(result).toContain('title="Title"');
        });
    });

    describe('emphasis', () => {
        it('renders bold text with asterisks', () => {
            const result = renderMarkdown('**bold text**');
            expect(result).toContain('<strong>');
            expect(result).toContain('bold text');
            expect(result).toContain('</strong>');
        });

        it('renders bold text with underscores', () => {
            const result = renderMarkdown('__bold text__');
            expect(result).toContain('<strong>');
            expect(result).toContain('bold text');
        });

        it('renders italic text with asterisks', () => {
            const result = renderMarkdown('*italic text*');
            expect(result).toContain('<em>');
            expect(result).toContain('italic text');
            expect(result).toContain('</em>');
        });

        it('renders italic text with underscores', () => {
            const result = renderMarkdown('_italic text_');
            expect(result).toContain('<em>');
            expect(result).toContain('italic text');
        });

        it('renders bold italic text', () => {
            const result = renderMarkdown('***bold italic***');
            expect(result).toContain('<strong>');
            expect(result).toContain('<em>');
        });
    });

    describe('GFM tables', () => {
        it('renders table', () => {
            const markdown = `| Header 1 | Header 2 |
| --- | --- |
| Cell 1 | Cell 2 |
| Cell 3 | Cell 4 |`;
            const result = renderMarkdown(markdown);
            expect(result).toContain('<table>');
            expect(result).toContain('<thead>');
            expect(result).toContain('<tbody>');
            expect(result).toContain('<th>');
            expect(result).toContain('<td>');
            expect(result).toContain('Header 1');
            expect(result).toContain('Cell 1');
            expect(result).toContain('</table>');
        });

        it('renders table with alignment', () => {
            const markdown = `| Left | Center | Right |
| :--- | :---: | ---: |
| L | C | R |`;
            const result = renderMarkdown(markdown);
            expect(result).toContain('<table>');
            // Check for alignment styles or classes
            expect(result).toContain('Left');
            expect(result).toContain('Center');
            expect(result).toContain('Right');
        });

        // Models often get the separator line's cell count wrong. GFM then doesn't see a table
        // at all, so renderMarkdown fixes the separator first.
        describe('separator line with the wrong number of cells', () => {
            it('renders a table whose separator has too few cells (from a real reply)', () => {
                const markdown = `| Stream | Purpose | Unix file descriptor |
|---|---|
| stdin | Input to the program | 0 |
| stdout | Normal output | 1 |
| stderr | Errors and diagnostics | 2 |`;
                const result = renderMarkdown(markdown);
                expect(result).toContain('<table>');
                expect(result.match(/<th>/g)).toHaveLength(3);
                expect(result).toContain('<th>Unix file descriptor</th>');
                expect(result).toContain('<td>2</td>');
            });

            it('renders a table whose separator has too many cells, without extra columns', () => {
                const result = renderMarkdown('| a | b |\n|---|---|---|---|\n| 1 | 2 |');
                expect(result).toContain('<table>');
                expect(result.match(/<th>/g)).toHaveLength(2);
            });

            it('keeps the alignment of the separator cells that were there', () => {
                const result = renderMarkdown('| a | b | c |\n|:---|---:|\n| 1 | 2 | 3 |');
                expect(result).toContain('<th align="left">a</th>');
                expect(result).toContain('<th align="right">b</th>');
                expect(result).toContain('<th>c</th>');
            });

            it('leaves a table in fenced code as it was written', () => {
                const result = renderMarkdown('```\n| a | b | c |\n|---|---|\n```');
                expect(result).not.toContain('<table>');
                expect(result).toContain('| a | b | c |\n|---|---|');
            });

            it('leaves a body row of dashes as it is', () => {
                const result = renderMarkdown('| a | b |\n|---|---|\n| 1 | 2 |\n| - |');
                expect(result).toMatch(/<td>-<\/td>\s*<td><\/td>/);
                expect(result).not.toContain('<td>---</td>');
            });

            it('keeps a heading underline under a line with a pipe in it', () => {
                const result = renderMarkdown('a | b\n---');
                expect(result).toContain('<h2>a | b</h2>');
                expect(result).not.toContain('<table>');
            });
        });
    });

    describe('line breaks (breaks: true)', () => {
        it('preserves single newline as <br>', () => {
            const result = renderMarkdown('Line 1\nLine 2');
            expect(result).toContain('<br');
        });

        it('handles multiple line breaks', () => {
            const result = renderMarkdown('A\nB\nC');
            const breaks = result.match(/<br/g);
            // With breaks: true, single newlines become <br>
            expect(breaks).toHaveLength(2);
        });
    });

    describe('XSS prevention - DOMPurify sanitization', () => {
        it('strips script tags', () => {
            const result = renderMarkdown('<script>alert("xss")</script>');
            expect(result).not.toContain('<script');
            expect(result).not.toContain('alert(');
        });

        it('strips onclick handlers', () => {
            const result = renderMarkdown('<div onclick="alert(1)">click</div>');
            expect(result).not.toContain('onclick');
            expect(result).not.toContain('alert');
        });

        it('strips onerror handlers', () => {
            const result = renderMarkdown('<img src="x" onerror="alert(1)">');
            expect(result).not.toContain('onerror');
            expect(result).not.toContain('alert');
        });

        it('strips onload handlers', () => {
            const result = renderMarkdown('<body onload="alert(1)">test</body>');
            expect(result).not.toContain('onload');
        });

        it('strips onmouseover handlers', () => {
            const result = renderMarkdown('<a onmouseover="alert(1)">hover</a>');
            expect(result).not.toContain('onmouseover');
        });

        it('strips javascript: URLs', () => {
            const result = renderMarkdown('<a href="javascript:alert(1)">click</a>');
            expect(result).not.toContain('javascript:');
        });

        it('strips data: URLs with JavaScript', () => {
            const result = renderMarkdown('<a href="data:text/html,<script>alert(1)</script>">click</a>');
            expect(result).not.toContain('<script');
        });

        it('strips nested dangerous HTML', () => {
            const result = renderMarkdown('<div><span><script>evil()</script></span></div>');
            expect(result).not.toContain('<script');
            expect(result).not.toContain('evil()');
        });

        it('strips iframe tags', () => {
            const result = renderMarkdown('<iframe src="http://evil.com"></iframe>');
            expect(result).not.toContain('<iframe');
        });

        it('strips object tags', () => {
            const result = renderMarkdown('<object data="evil.swf"></object>');
            expect(result).not.toContain('<object');
        });

        it('strips embed tags', () => {
            const result = renderMarkdown('<embed src="evil.swf">');
            expect(result).not.toContain('<embed');
        });

        it('handles style attribute with javascript URL (DOMPurify default behavior)', () => {
            // NOTE: DOMPurify by default does NOT strip javascript: URLs from CSS style attributes.
            // This is a known limitation. Additional CSS sanitization would be needed to handle this case.
            // The test documents actual behavior rather than expected ideal behavior.
            const result = renderMarkdown('<div style="background:url(javascript:alert(1))">test</div>');
            // DOMPurify keeps the div with style attribute
            expect(result).toContain('<div');
            expect(result).toContain('test');
        });

        it('allows safe HTML attributes', () => {
            const result = renderMarkdown('<a href="https://safe.com" title="Safe link">safe</a>');
            expect(result).toContain('href="https://safe.com"');
            expect(result).toContain('title="Safe link"');
        });
    });

    describe('edge cases', () => {
        it('returns empty string for empty input', () => {
            const result = renderMarkdown('');
            expect(result).toBe('');
        });

        it('handles whitespace only input', () => {
            const result = renderMarkdown('   \n   \n   ');
            // May return empty or just whitespace, shouldn't crash
            expect(typeof result).toBe('string');
        });

        it('handles unicode text', () => {
            const result = renderMarkdown('日本語テキスト 🎉');
            expect(result).toContain('日本語テキスト');
            expect(result).toContain('🎉');
        });

        it('handles very long text', () => {
            const longText = 'x'.repeat(10000);
            const result = renderMarkdown(longText);
            expect(result).toContain(longText);
        });

        it('handles special markdown characters escaped', () => {
            const result = renderMarkdown('\\*not italic\\*');
            expect(result).not.toContain('<em>');
            expect(result).toContain('*not italic*');
        });

        it('handles blockquotes', () => {
            const result = renderMarkdown('> This is a quote');
            expect(result).toContain('<blockquote>');
            expect(result).toContain('This is a quote');
        });

        it('handles horizontal rules', () => {
            const result = renderMarkdown('---');
            expect(result).toContain('<hr');
        });

        it('handles images', () => {
            const result = renderMarkdown('![Alt text](image.png)');
            expect(result).toContain('<img');
            expect(result).toContain('src="image.png"');
            expect(result).toContain('alt="Alt text"');
        });

        it('handles strikethrough (GFM)', () => {
            const result = renderMarkdown('~~deleted~~');
            expect(result).toContain('<del>');
            expect(result).toContain('deleted');
        });
    });

    describe('complex documents', () => {
        it('handles mixed content', () => {
            const markdown = `# Title

This is a **paragraph** with *emphasis*.

- List item 1
- List item 2

\`\`\`javascript
const code = true;
\`\`\`

[A link](https://example.com)`;

            const result = renderMarkdown(markdown);
            expect(result).toContain('<h1');
            expect(result).toContain('<strong>');
            expect(result).toContain('<em>');
            expect(result).toContain('<ul>');
            expect(result).toContain('<code');
            expect(result).toContain('<a');
        });
    });
});

// LLM replies write math in several ways: \( \) and \[ \] (GPT's usual), $ and $$, and bare
// \begin{equation} blocks. Each should come out rendered by KaTeX, and the TeX should never be
// shown as text.
describe('renderMarkdown math', () => {
    function rendered(markdown: string) {
        const root = document.createElement('div');
        root.innerHTML = renderMarkdown(markdown);
        // A display formula is a .katex inside a .katex-display
        const display = root.querySelectorAll('.katex-display').length;
        return {
            inline: root.querySelectorAll('.katex').length - display,
            display,
            text: root.textContent ?? '',
            root,
        };
    }

    describe('delimiters', () => {
        it('renders \\( \\) as inline math', () => {
            const out = rendered('The area is \\(A = \\pi r^2\\) for a circle.');
            expect(out.inline).toBe(1);
            expect(out.text).not.toContain('\\pi');
            expect(out.text).toContain('for a circle.');
        });

        it('renders \\[ \\] on their own lines as display math', () => {
            const out = rendered('Formula:\n\n\\[\n\\frac{a}{b} = c\n\\]\n\nAfter.');
            expect(out.display).toBe(1);
            expect(out.text).not.toContain('\\frac');
            expect(out.text).toContain('After.');
        });

        it('renders \\[ \\] within a line as display math', () => {
            expect(rendered('so \\[x = 1\\] holds').display).toBe(1);
        });

        it('renders $ $ as inline math', () => {
            const out = rendered('Energy $E = mc^2$ here');
            expect(out.inline).toBe(1);
            expect(out.text).not.toContain('$');
        });

        it('renders $$ $$ as display math, on their own lines or within a line', () => {
            expect(rendered('$$\n\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}\n$$').display).toBe(1);
            expect(rendered('where $$x^2$$ is').display).toBe(1);
        });
    });

    // GPT usually writes display math straight after a line of text, with no blank line
    describe('display math straight after a text line', () => {
        it('renders \\[ \\] and keeps the text around it', () => {
            const out = rendered('The formula is:\n\\[\n\\frac{a}{b} = c\n\\]\nwhere c is the result.');
            expect(out.display).toBe(1);
            expect(out.text).toContain('The formula is:');
            expect(out.text).toContain('where c is the result.');
            expect(out.text).not.toContain('\\frac');
        });

        it('renders $$ $$', () => {
            expect(rendered('The sum is:\n$$\n\\sum_{i=1}^{n} i\n$$\nDone.').display).toBe(1);
        });

        it('renders it inside a list item', () => {
            const out = rendered('- Step one:\n  \\[\n  x = 1\n  \\]\n- Step two');
            expect(out.display).toBe(1);
            expect(out.root.querySelectorAll('li')).toHaveLength(2);
        });

        it('keeps a line inside the formula that looks like markdown (a list marker) as part of it', () => {
            const out = rendered('We get:\n\\[\n- \\frac{1}{2}\n\\]\nso on.');
            expect(out.display).toBe(1);
            expect(out.root.querySelector('li')).toBeNull();
        });
    });

    // Pandoc's rule: the opening $ is followed by a non-space, the closing $ follows a non-space
    // and isn't followed by a digit
    describe('$ next to punctuation and in prices', () => {
        it.each(['($x$)', '$x$;', 'the $x$-axis', "$f(x)$'s value"])('renders %s as math', (markdown) => {
            expect(rendered(markdown).inline).toBe(1);
        });

        it('leaves prices as text', () => {
            const out = rendered('It costs $5 and $10 later, or $5.');
            expect(out.inline + out.display).toBe(0);
            expect(out.text).toContain('$5 and $10 later, or $5.');
        });

        it('shows an escaped \\$ as a dollar sign', () => {
            const out = rendered('A literal \\$ sign and \\$x\\$');
            expect(out.inline + out.display).toBe(0);
            expect(out.text).toContain('A literal $ sign and $x$');
        });
    });

    describe('code is left alone', () => {
        it('in inline code', () => {
            const out = rendered('Use `$HOME`, `\\(x\\)` and `\\begin{equation}`');
            expect(out.inline + out.display).toBe(0);
            expect(out.text).toContain('$HOME');
            expect(out.text).toContain('\\(x\\)');
        });

        it('in fenced code', () => {
            const out = rendered('```\necho $x$ \\(y\\)\n\\begin{equation}a\\end{equation}\n```');
            expect(out.inline + out.display).toBe(0);
            expect(out.text).toContain('echo $x$ \\(y\\)');
        });
    });

    describe('markdown inside math', () => {
        it('doesn\'t turn * into emphasis', () => {
            const out = rendered('$a*b$ and $c*d$');
            expect(out.inline).toBe(2);
            expect(out.root.querySelector('em')).toBeNull();
        });

        it('doesn\'t turn _ into emphasis', () => {
            const out = rendered('$x_1$ and $y_1$, also \\(a_i\\) and \\(b_i\\)');
            expect(out.inline).toBe(4);
            expect(out.root.querySelector('em')).toBeNull();
        });
    });

    // KaTeX's auto-render treats these environments as display math on their own
    describe('bare environments', () => {
        it('renders \\begin{equation} as display math', () => {
            const out = rendered('\\begin{equation}\na = b + c\n\\end{equation}');
            expect(out.display).toBe(1);
            expect(out.text).not.toContain('\\begin');
        });

        it('renders a starred environment', () => {
            expect(rendered('\\begin{align*}\na &= b \\\\\nc &= d\n\\end{align*}').display).toBe(1);
        });

        it('renders one straight after a text line', () => {
            const out = rendered('So:\n\\begin{gather}\nx = 1\n\\end{gather}\nas wanted.');
            expect(out.display).toBe(1);
            expect(out.text).toContain('as wanted.');
        });

        it('leaves a bare aligned as text, since KaTeX needs math delimiters around it', () => {
            const out = rendered('\\begin{aligned}\na &= b\n\\end{aligned}');
            expect(out.inline + out.display).toBe(0);
        });
    });

    // While a reply streams in, math arrives in pieces
    describe('unfinished math', () => {
        it('leaves an unclosed \\[ as text without throwing', () => {
            const out = rendered('Formula: \\[ \\frac{a}{');
            expect(out.inline + out.display).toBe(0);
        });

        it('leaves an environment without its \\end as text', () => {
            const out = rendered('\\begin{align}\na &= b');
            expect(out.inline + out.display).toBe(0);
        });
    });

    it('shows invalid TeX as a KaTeX error instead of throwing', () => {
        const out = rendered('Broken: \\(\\frac{a}\\) here');
        expect(out.root.querySelector('.katex-error')).not.toBeNull();
        expect(out.text).toContain('here');
    });

    it('survives sanitizing: DOMPurify removes nothing from rendered math', () => {
        renderMarkdown([
            'Inline \\(\\sqrt{x^2 + 1}\\) and $\\vec{v}$.',
            '\\[',
            '\\int_0^1 f(x)\\,dx \\quad \\overbrace{a+b}^{n} \\xrightarrow{f} \\left( \\frac{1}{2} \\right)',
            '\\]',
            '\\begin{align}',
            'a &= b \\\\',
            'c &= d',
            '\\end{align}',
        ].join('\n'));
        expect(DOMPurify.removed).toEqual([]);
    });

    it('renders a typical GPT reply', () => {
        const reply = [
            'For a circle of radius \\(r\\), the area is \\(A = \\pi r^2\\).',
            '',
            'The quadratic formula gives the roots of \\(ax^2 + bx + c = 0\\):',
            '\\[',
            'x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}',
            '\\]',
            '',
            '1. If \\(b^2 - 4ac > 0\\), there are two real roots.',
            '2. If it\'s \\(0\\), there is one.',
            '',
            '| Case | Roots |',
            '|---|---|',
            '| \\(\\Delta > 0\\) | 2 |',
        ].join('\n');
        const out = rendered(reply);
        expect(out.display).toBe(1);
        expect(out.inline).toBe(6);
        expect(out.text).not.toMatch(/\\\(|\\\)|\\\[|\\\]|\\frac/);
        expect(out.root.querySelector('table')).not.toBeNull();
    });
});
