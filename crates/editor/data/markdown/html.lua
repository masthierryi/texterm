-- The HTML inside Markdown, as in a README of GitHub, in any engine.
--
-- Pandoc leaves each tag loose in the middle of the text, and a PDF made by LaTeX or
-- Typst loses all of them. The idea: write the document as HTML and read it again,
-- because the HTML reader of Pandoc already understands tables, bold, images and
-- breaks. What has no HTML inside goes around it, in marked places, and so notes,
-- formulas and citations do not change. Then what Pandoc cannot draw (center, <kbd>,
-- <details>, colors) becomes LaTeX or Typst here.
--
-- Nothing of the original HTML reaches the PDF: scripts, `onclick` and frames disappear
-- in the reading, and an address only passes through `is_safe`.

local ROOT = os.getenv("TEXTERM_ROOT") or ""
local IS_OFFLINE = os.getenv("TEXTERM_OFFLINE") == "1"
local BLOCKED = os.getenv("TEXTERM_BLOCKED") or "Image blocked"
local IS_TEX = FORMAT:match("latex") ~= nil
local IS_TYPST = FORMAT == "typst"

local COLORS = {
  black = "000000", white = "FFFFFF", red = "D1242F", green = "1A7F37", blue = "0969DA",
  yellow = "D4A72C", orange = "BC4C00", purple = "8250DF", pink = "BF3989", gray = "6E7781",
  grey = "6E7781", brown = "8B5A2B", cyan = "1B7C83", magenta = "BF3989", teal = "1B7C83",
  navy = "0A3069", gold = "D4A72C", silver = "AFB8C1", maroon = "82071E", olive = "7D4E00",
}

-- `#abc`, `#aabbcc`, `rgb(1, 2, 3)` or a name, in six digits.
local function color(text)
  text = (text or ""):lower():gsub("%s", "")
  local short = text:match("^#(%x%x%x)$")
  if short then
    return (short:gsub("%x", "%0%0")):upper()
  end
  local r, g, b = text:match("^rgba?%((%d+),(%d+),(%d+)")
  if r then
    return string.format("%02X%02X%02X", math.min(r, 255), math.min(g, 255), math.min(b, 255))
  end
  local long = text:match("^#(%x%x%x%x%x%x)$")
  return long and long:upper() or COLORS[text]
end

local function css(style, name)
  for key, value in (style or ""):gmatch("([%w-]+)%s*:%s*([^;]+)") do
    if key:lower() == name then
      return value
    end
  end
end

-- A path inside the project, or a network address when there is a network.
-- `ROOT` ends in "/" and only has slashes like that.
local function is_safe(target)
  local scheme = target:match("^%s*(%a[%w+.-]+):")
  if scheme then
    scheme = scheme:lower()
    return (scheme == "https" or scheme == "http") and not IS_OFFLINE
      or scheme == "data" and target:match("^%s*data:image/") ~= nil
  end
  local path = target:gsub("%%(%x%x)", function(x) return string.char(tonumber(x, 16)) end)
  path = path:gsub("\\", "/")
  if path:match("^/") or path:match("^%s*%a:") then
    local is_inside = path:lower():find(ROOT:lower(), 1, true) == 1
    return ROOT ~= "" and is_inside and not path:find("..", 1, true)
  end
  local depth = tonumber(os.getenv("TEXTERM_DEPTH")) or 0
  for part in path:gmatch("[^/\\]+") do
    if part == ".." then
      depth = depth - 1
    elseif part ~= "." then
      depth = depth + 1
    end
    if depth < 0 then
      return false
    end
  end
  return true
end

local function has_html(element)
  local found = false
  local function look(raw)
    found = found or raw.format:match("html") ~= nil
  end
  element:walk({ RawInline = look, RawBlock = look })
  return found
end

local kept = {}
local function keep(element)
  kept[#kept + 1] = element
  return "tx-" .. #kept
end

-- The text in HTML, with `tx-N` in the place of what must not change.
local function as_html(blocks)
  local parts = {}
  for _, block in ipairs(blocks) do
    if block.t == "RawBlock" and block.format:match("html") then
      parts[#parts + 1] = block.text
    elseif not has_html(pandoc.Div({ block })) then
      parts[#parts + 1] = '<div id="' .. keep(block) .. '"></div>'
    elseif block.t == "Div" then
      local open = pandoc.write(pandoc.Pandoc({ pandoc.Div({}, block.attr) }), "html")
      parts[#parts + 1] = open:gsub("%s*</div>%s*$", "") .. as_html(block.content) .. "</div>"
    else
      local function mark(inline)
        if inline.t ~= "RawInline" or not inline.format:match("html") then
          return pandoc.Span({ pandoc.Str("·") }, pandoc.Attr(keep(inline)))
        end
      end
      local marked = pandoc.Div({ block }):walk({
        Note = mark, Math = mark, Cite = mark, RawInline = mark, Code = mark,
      })
      parts[#parts + 1] = pandoc.write(pandoc.Pandoc(marked.content), "html")
    end
  end
  return table.concat(parts, "\n")
end

-- What the HTML reader ignores, in terms it understands.
local function prepared(html)
  html = html:gsub("<(/?)(%a[%w]*)", function(slash, name) return "<" .. slash .. name:lower() end)
  html = html:gsub("<!%-%-.-%-%->", "")
  for _, name in ipairs({ "script", "style", "iframe", "object", "noscript", "template", "form" }) do
    html = html:gsub("<" .. name .. "[%s>].-</" .. name .. ">", "")
  end
  html = html:gsub("<p(%s[^>]-align[^>]*)>(.-)</p>", "<div%1>%2</div>")
  html = html:gsub("<center[^>]*>", '<div align="center">'):gsub("</center>", "</div>")
  html = html:gsub("<details[^>]*>", '<div class="tx-details">'):gsub("</details>", "</div>")
  html = html:gsub("<summary[^>]*>", '<div class="tx-summary">'):gsub("</summary>", "</div>")
  html = html:gsub("<font([^>]-)color=[\"']?([#%w]+)[\"']?([^>]*)>", '<span style="color:%2">')
  return html:gsub("</font>", "</span>")
end

local restore = {
  Span = function(span)
    local n = span.identifier:match("^tx%-(%d+)$")
    return n and kept[tonumber(n)] or nil
  end,
  Div = function(div)
    local n = div.identifier:match("^tx%-(%d+)$")
    return n and kept[tonumber(n)] or nil
  end,
}

local function read_html(doc)
  if not pandoc.write or not has_html(pandoc.Div(doc.blocks)) then
    return
  end
  local styles = {}
  if FORMAT:match("html") then
    for _, block in ipairs(doc.blocks) do
      local text = block.t == "RawBlock" and block.text:match("^%s*<[Ss][Tt][Yy][Ll][Ee][^>]*>(.*)</")
      if text then
        -- A style sheet fetches nothing: neither another sheet nor images.
        text = text:gsub("@import[^;]*;?", ""):gsub("[Uu][Rr][Ll]%s*%b()", "none"):gsub("<", "")
        styles[#styles + 1] = pandoc.RawBlock("html", "<style>" .. text .. "</style>")
      end
    end
  end
  local read = pandoc.read(prepared(as_html(doc.blocks)), "html")
  local blocks = pandoc.Div(read.blocks):walk(restore).content
  -- Inside what was kept there may be another mark, but not other HTML.
  doc.blocks = pandoc.Blocks(styles) .. blocks
end

local function tex(text) return pandoc.RawInline("latex", text) end
local function typ(text) return pandoc.RawInline("typst", text) end

local function wrapped(content, open, close)
  local out = pandoc.Inlines({ open })
  out:extend(content)
  out:insert(close)
  return out
end

local function painted(span)
  local ink = color(css(span.attributes.style, "color"))
  local back = color(css(span.attributes.style, "background-color") or css(span.attributes.style, "background"))
  if span.classes:includes("mark") then
    back = back or "FFF3A3"
  end
  local content = span.content
  if span.classes:includes("kbd") then
    if IS_TEX then
      return wrapped(content, tex("{\\setlength{\\fboxsep}{2pt}\\fbox{\\footnotesize\\ttfamily "), tex("}}"))
    elseif IS_TYPST then
      local box = "#box(stroke: 0.5pt + gray, radius: 2pt, inset: (x: 3pt), outset: (y: 2pt))[#text(0.85em)["
      return wrapped(content, typ(box), typ("]]"))
    end
  end
  if IS_TEX then
    if ink then content = wrapped(content, tex("\\textcolor[HTML]{" .. ink .. "}{"), tex("}")) end
    if back then content = wrapped(content, tex("{\\setlength{\\fboxsep}{1pt}\\colorbox[HTML]{" .. back .. "}{\\strut "), tex("}}")) end
  elseif IS_TYPST then
    if ink then content = wrapped(content, typ('#text(fill: rgb("' .. ink .. '"))['), typ("]")) end
    if back then content = wrapped(content, typ('#highlight(fill: rgb("' .. back .. '"))['), typ("]")) end
  end
  if css(span.attributes.style, "font-weight") == "bold" then
    content = pandoc.Inlines({ pandoc.Strong(content) })
  end
  if css(span.attributes.style, "font-style") == "italic" then
    content = pandoc.Inlines({ pandoc.Emph(content) })
  end
  return content ~= span.content and content or nil
end

local SIDES = { center = { "center", "center" }, right = { "flushright", "right" }, left = { "flushleft", "left" } }

local function placed(blocks, side)
  local names = SIDES[(side or ""):lower():match("%a+")]
  if not names then
    return nil
  end
  if not (IS_TEX or IS_TYPST) then
    return pandoc.Div(blocks, { style = "text-align: " .. names[2] })
  end
  local out = pandoc.Blocks({})
  if IS_TEX then
    out:insert(pandoc.RawBlock("latex", "\\begin{" .. names[1] .. "}"))
    out:extend(blocks)
    out:insert(pandoc.RawBlock("latex", "\\end{" .. names[1] .. "}"))
  else
    out:insert(pandoc.RawBlock("typst", "#align(" .. names[2] .. ")["))
    out:extend(blocks)
    out:insert(pandoc.RawBlock("typst", "]"))
  end
  return out
end

-- A figure inside a center is an image in the middle of the line, without a caption.
local function without_figures(blocks)
  return pandoc.Div(blocks):walk({
    Figure = function(figure)
      local images = pandoc.Inlines({})
      figure:walk({ Image = function(image) images:insert(image) end })
      return pandoc.Para(images)
    end,
  }).content
end

-- In a README the width is in pixels, without a unit: 96 in an inch.
local function sized(image)
  for _, name in ipairs({ "width", "height" }) do
    local pixels = (image.attributes[name] or ""):match("^%s*(%d+)%s*p?x?%s*$")
    if pixels then
      image.attributes[name] = string.format("%.3fin", tonumber(pixels) / 96)
    end
  end
  return image
end

local draw = {
  Span = painted,
  Image = sized,
  Header = function(header)
    local side = header.attributes.align or css(header.attributes.style, "text-align")
    header.attributes.align = nil
    return placed({ header }, side)
  end,
  Div = function(div)
    if div.classes:includes("tx-summary") then
      local plain = { Strong = function(strong) return strong.content end }
      local text = pandoc.Div(div.content):walk(plain).content
      return pandoc.Para({ pandoc.Strong(pandoc.utils.blocks_to_inlines(text)) })
    elseif div.classes:includes("tx-details") then
      local first = table.remove(div.content, 1)
      return first and pandoc.Blocks({ first, pandoc.BlockQuote(div.content) }) or {}
    end
    local side = div.attributes.align or css(div.attributes.style, "text-align")
    return placed(without_figures(div.content), side)
  end,
}

local function clean(element)
  for name in pairs(element.attributes) do
    if name:lower():match("^on") then
      element.attributes[name] = nil
    end
  end
  return element
end

-- Resolve network images once, before Pandoc turns them into temporary
-- files with opaque names. Report a filename, never a signed query string.
local function picture(image)
  local src = image.src
  local path = src:match("^[^?#]*")
  local name = path:match("([^/\\]+)$") or "?"
  if src:lower():match("^data:") then name = "data" end
  local function omit(reason)
    local warning = (os.getenv("TEXTERM_WARNING") or "Warning") .. ": " .. reason
    io.stderr:write("[texterm] ", warning, " (", name:gsub("%c", ""), ")\n")
    local alt = pandoc.utils.stringify(image.caption)
    return pandoc.Emph({ pandoc.Str("[" .. reason .. ": " .. (alt ~= "" and alt or name) .. "]") })
  end
  if not is_safe(src) then return omit(BLOCKED) end
  local svg = os.getenv("TEXTERM_SVG") or "SVG omitted: use PNG or PDF for TeX"
  if IS_TEX and (path:lower():match("%.svgz?$") or src:lower():match("^data:image/svg")) then
    return omit(svg)
  end
  if src:lower():match("^%s*https?://") then
    local ok, mime, data = pcall(pandoc.mediabag.fetch, src)
    if not ok or not data or not mime or not mime:match("^image/") then
      local error = tostring(mime)
      local code = error:match("HTTP[^%d]*(%d%d%d)") or error:match("statusCode = (%d%d%d)")
      local reason = os.getenv("TEXTERM_DOWNLOAD") or "Image download failed"
      return omit(code and reason .. " (HTTP " .. code .. ")" or reason)
    end
    if IS_TEX and mime:match("svg") then return omit(svg) end
    pandoc.mediabag.insert(src, mime, data)
  end
  return clean(image)
end

local safe = {
  Image = picture,
  Link = function(link)
    local scheme = link.target:match("^%s*(%a[%w+.-]+):")
    if scheme and not ({ http = 1, https = 1, mailto = 1, doi = 1, tel = 1, ftp = 1 })[scheme:lower()] then
      return link.content
    end
    return clean(link)
  end,
  Span = clean,
  Div = clean,
}

function Pandoc(doc)
  read_html(doc)
  doc.blocks = pandoc.Div(doc.blocks):walk(safe):walk(draw).content
  return doc
end
