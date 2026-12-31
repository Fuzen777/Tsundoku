// The cases of the Page Restyling test, run in the page itself: each says what it checked and whether it held.

const results = []
/** For a look at how far it got. */
window.__checks = results
const check = (name, ok, detail = '') => results.push({ name, ok: Boolean(ok), detail: String(detail) })
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
const $ = (selector) => document.querySelector(selector)
const box = (el) => el.getBoundingClientRect()

/** Waits until `condition` holds, for up to `ms`. */
async function until(condition, ms = 3000) {
  const end = performance.now() + ms
  while (performance.now() < end) {
    if (condition()) return true
    await pause(30)
  }
  return Boolean(condition())
}

function items() {
  const host = document.querySelector('[data-tsundoku-restyle-overlay-host]')
  return host ? Array.from(host.shadowRoot.querySelectorAll('.item[data-visible="1"]')) : []
}

/** The marks that show inside the window: those past its edges are drawn ahead of a scroll, whatever covers the page. */
function itemsInSight() {
  return items().filter((item) => {
    const rect = box(item)
    const left = Math.max(rect.left, 0)
    const top = Math.max(rect.top, 0)
    const right = Math.min(rect.right, innerWidth)
    const bottom = Math.min(rect.bottom, innerHeight)
    return left < right && top < bottom && showsAt(item, (left + right) / 2, (top + bottom) / 2)
  })
}

/** The marks drawn over a picture. */
function markOf(img) {
  const rect = box(img)
  return items().find((item) => {
    const frame = box(item.querySelector('.frame'))
    return item.dataset.kind === 'media' && Math.abs(frame.left - rect.left) < 2 && Math.abs(frame.top - rect.top) < 2
  })
}

/** The badge drawn on the same line as an element's text, near its end. */
function badgeBeside(el, reach = 60) {
  const range = document.createRange()
  range.selectNodeContents(el)
  const lines = Array.from(range.getClientRects()).filter((rect) => rect.width > 1)
  return items().find((item) => {
    if (item.dataset.kind !== 'link') return false
    const rect = box(item)
    const y = rect.top + rect.height / 2
    return lines.some((line) => y > line.top && y < line.bottom && rect.left > line.left - 30 && rect.right < line.right + reach)
  })
}

const context = document.createElement('canvas').getContext('2d')

/** Whether a mark shows at a point of the window, with what's cut out of it. */
function showsAt(item, x, y) {
  const rect = box(item)
  if (x < rect.left || x > rect.right || y < rect.top || y > rect.bottom) return false
  const clip = item.style.clipPath
  if (!clip) return true
  const [, rule, data] = /path\((?:(evenodd|nonzero),\s*)?"([^"]+)"\)/.exec(clip) ?? []
  return context.isPointInPath(new Path2D(data), x - rect.left, y - rect.top, rule ?? 'nonzero')
}

/** Has the browser itself click, move or press a key, as a person would (`doAsked` in run.mjs). */
async function act(what) {
  window.__asked = what
  await until(() => !window.__asked, 5000)
}
const middleOf = (el) => ({ x: box(el).left + box(el).width / 2, y: box(el).top + box(el).height / 2 })
const menu = () => document.querySelector('[data-tsundoku-restyle-overlay-host]')?.shadowRoot.querySelector('.menu')
const menuItems = () => Array.from(menu()?.querySelectorAll('.menu-item') ?? [])

const kindOf = (el) => el.dataset.tsundokuKind ?? null

export async function run({ setStyle, layoutBefore, statusesSeen }) {
  await until(() => items().length > 10)
  // While its box is still given time to get a picture.
  const boxed = $('#boxed')
  const boxedImg = document.createElement('img')
  boxedImg.src = '/pic.svg'
  boxedImg.className = 'pic'
  boxed.prepend(boxedImg)
  await pause(300)

  // ---- Text links
  const sentence = $('#sentence a')
  let badge = badgeBeside(sentence)
  const after = document.createRange()
  after.selectNodeContents($('#sentence').lastChild)
  check('A link in a sentence has its badge beside its last word', badge && Math.abs(box(badge).left - box(sentence).right + 22) < 8, badge && `${box(badge).left} / ${box(sentence).right}`)
  check('The words after it leave room for the badge', badge && after.getClientRects()[0].left >= box(badge).right - 1)

  const alone = $('#alone a div')
  badge = badgeBeside(alone)
  const text = document.createRange()
  text.selectNodeContents(alone)
  check('A block in a link has its badge on the same line', badge && box(badge).left - text.getBoundingClientRect().right < 8 && box(badge).top >= box(alone).top - 2)
  check('It needs no room of its own', !alone.hasAttribute('data-tsundoku-room'))

  for (const [name, el] of [['A title cut in the link', $('#cut')], ['A title cut around the link', $('#cut-outside')], ['A title cut after two lines', $('#clamp')]]) {
    const cut = items().find((item) => item.dataset.kind === 'link' && box(item).left > box(el).left && box(item).right <= box(el).right + 1 && box(item).top >= box(el).top - 2 && box(item).bottom <= box(el).bottom + 2)
    check(`${name} keeps its badge in sight`, cut, JSON.stringify(box(el)))
    check(`${name} keeps its width`, Math.abs(box(el).width - layoutBefore.widths[el.id]) < 1, `${layoutBefore.widths[el.id]} → ${box(el).width}`)
  }

  const full = $('#full a')
  badge = badgeBeside(full)
  check('A title that fills its block still fits on one line', badge && Math.abs(box(full).height - layoutBefore.heights.full) < 2 && box(badge).right <= box(full).right + 1)

  const spread = $('#spread')
  badge = badgeBeside(spread)
  check('A spread-out link has its badge beside its text', badge && box(badge).right <= box(spread).right + 1)

  $('#rtl').scrollIntoView({ block: 'center' })
  await until(() => badgeBeside($('#rtl')))
  badge = badgeBeside($('#rtl'))
  check('A right-to-left link has its badge on its left', badge && box(badge).right <= box($('#rtl')).right - 20)

  window.scrollTo(0, 0)
  const scrolledAt = performance.now()
  await until(() => markOf($('#covered img')))
  check('Marks are back soon after a scroll', performance.now() - scrolledAt < 600, `${Math.round(performance.now() - scrolledAt)} ms, scrollY ${scrollY}, ${items().map((item) => `${item.dataset.kind[0]}${Math.round(box(item).top)}`).join(' ')}`)

  // ---- Pictures
  const covered = $('#covered img')
  let mark = markOf(covered)
  check('A picture has its outline and badge', mark && mark.dataset.highlight === 'outline' && mark.dataset.badge === '1')
  const corner = mark && box(mark.querySelector('.badge'))
  check('The badge is at the bottom left', corner && corner.left - box(covered).left < 12 && box(covered).bottom - corner.bottom < 12)
  $('#decorated').scrollIntoView({ block: 'center' })
  await until(() => markOf($('#decorated img')))
  check('A rounded card rounds its outline', markOf($('#rounded img'))?.querySelector('.frame').style.borderRadius.includes('16px'))
  mark = markOf($('#decorated img'))
  check("The site's own caption and labels on a picture don't cut its marks", mark && !mark.style.clipPath, mark?.style.clipPath)

  // ---- States
  $('#states').scrollIntoView({ block: 'center' })
  await until(() => markOf($('#running img')))
  const badgeOf = (item) => item?.querySelector('.badge')
  const colorOf = (item) => item && getComputedStyle(badgeOf(item)).backgroundColor
  check('What waits has a blue badge', colorOf(markOf($('#pending img'))) === 'rgb(22, 94, 131)' && markOf($('#pending img')).dataset.state === 'pending')
  check('What needs you has an amber badge and outline', colorOf(markOf($('#needs-you img'))) === 'rgb(180, 83, 9)' && getComputedStyle(markOf($('#needs-you img')).querySelector('.frame')).boxShadow.includes('rgb(180, 83, 9)'))
  check('Its link has the same badge', colorOf(badgeBeside($('#needs-you-link'))) === 'rgb(180, 83, 9)')
  check('The tooltip names the state', $('#needs-you').title === 'Needs You in Tsundoku' && $('#pending').title === 'Pending in Tsundoku')
  check("Custom CSS still finds only its two states", $('#needs-you').dataset.tsundokuStatus === 'queued' && $('#needs-you').dataset.tsundokuState === 'needs-you')
  check("A download of an unknown size turns", badgeOf(badgeBeside($('#unknown-link')))?.dataset.turns === '1')
  const filled = () => Number.parseFloat(badgeOf(markOf($('#running img')))?.querySelector('.ring')?.getAttribute('stroke-dasharray') ?? 'NaN')
  const start = filled()
  check('A ring fills as the download goes on', await until(() => filled() > start + 5, 4000), `${start} → ${filled()}`)
  check('Once done, it turns into a green check', await until(() => markOf($('#running img'))?.dataset.state === 'downloaded' && colorOf(markOf($('#running img'))) === 'rgb(21, 128, 61)', 6000))
  mark = markOf($('#partly img'))
  const counted = badgeOf(mark)
  check('A post in part says how much of it was downloaded', counted?.textContent === '3 / 12' && colorOf(mark) === 'rgb(180, 83, 9)' && $('#partly').title === '3 of 12 Downloaded in Tsundoku')
  check('Its badge is as wide as its words, in the corner', counted && box(counted).width > box(counted).height * 1.7 && box(counted).left - box($('#partly img')).left < 12)
  badge = badgeBeside($('#partly-link'))
  check("Its link has the count too, with room for it", badge?.textContent === '3 / 12' && box(badge).right <= box($('#after-partly')).left + 1, badge && `${box(badge).right} / ${box($('#after-partly')).left}`)
  check("The words fit in the badge", badge && badgeOf(badge).scrollWidth <= Math.ceil(box(badge).width))

  // ---- Creators in Feeds
  $('#creators').scrollIntoView({ block: 'center' })
  const name = $('#name')
  check('A creator in Feeds has a Following mark after their name', await until(() => badgeBeside(name, 110)?.textContent === 'Following') && name.title === 'Following in Tsundoku')
  badge = badgeBeside(name, 110)
  check('Its words fit', badge && badgeOf(badge).scrollWidth <= Math.ceil(box(badge).width) && badgeOf(badge).querySelector('.sign'))
  check('Only once beside their picture and their handle', !$('#avatar').dataset.tsundokuFollowing && !$('#handle').dataset.tsundokuFollowing && !$('#avatar img').dataset.tsundokuMedia)
  check("The site's own tabs have none, nor another creator", !$('#tab').dataset.tsundokuFollowing && !$('#other').dataset.tsundokuFollowing)
  check('A name as narrow as its text grows for the word', badgeBeside($('#grows'), 110)?.textContent === 'Following')
  const narrow = $('#narrow')
  badge = badgeBeside(narrow)
  check('Without room for the word, only its icon shows', badge && badge.textContent === '' && Math.abs(box(badge).width - box(badge).height) < 1 && narrow.title === 'Their page \u2014 Following in Tsundoku', badge && box(badge).width)
  check('The name keeps its color, without a tint', !name.hasAttribute('data-tsundoku-tint') && !name.dataset.tsundokuStatus)
  window.__followed.clear()
  window.__heard.forEach((listener) => listener({ type: 'tsundokuRefreshStatuses', revision: 9 }))
  check('Unfollowed, the marks go', await until(() => !badgeBeside(name, 110) && !badgeBeside(narrow)) && !name.hasAttribute('title') && narrow.title === 'Their page')
  window.__followed.add('aoi')
  window.__heard.forEach((listener) => listener({ type: 'tsundokuRefreshStatuses', revision: 10 }))
  check('Followed again, they come back', await until(() => badgeBeside(name, 110)))
  $('#states').scrollIntoView({ block: 'center' })
  await until(() => markOf($('#running img')))

  const fresh = $('#new')
  check("A link that isn't in Tsundoku has no mark", kindOf(fresh) === null)
  const tell = (message) => window.__heard.forEach((listener) => listener(message))
  window.__sent[fresh.href] = { state: 'pending' }
  tell({ type: 'tsundokuRefreshStatuses', revision: 1 })
  check('It gets one once Tsundoku has it', await until(() => fresh.dataset.tsundokuState === 'pending' && badgeBeside(fresh)))
  window.__sent[fresh.href] = { state: 'downloading', progress: 0.5 }
  tell({ type: 'tsundokuRefreshStatuses', revision: 2 })
  check('The mark follows its download', await until(() => fresh.dataset.tsundokuState === 'downloading'))
  tell({ type: 'tsundokuUrlStatus', statuses: { [fresh.href]: 'queued' } })
  check("The extension's own word that it was sent doesn't undo that", fresh.dataset.tsundokuState === 'downloading')
  window.__sent[fresh.href] = undefined
  check('It goes once Tsundoku no longer has it', await until(() => kindOf(fresh) === null && !badgeBeside(fresh)))

  // Both said to be sent just before the page has them, as when a page opens right after a download was taken.
  const toldOf = (path) => {
    const link = document.createElement('a')
    link.href = path
    link.textContent = 'Just sent'
    tell({ type: 'tsundokuUrlStatus', statuses: { [link.href]: 'queued' } })
    fresh.after(link)
    return link
  }
  const [toldDone, toldNothing] = [toldOf('/work/d-told'), toldOf('/other/told')]
  check("What the extension said before the page asked doesn't stay", await until(() => toldDone.dataset.tsundokuState === 'downloaded' && kindOf(toldNothing) === null), `${toldDone.dataset.tsundokuState}, ${toldNothing.dataset.tsundokuState}`)
  toldDone.remove()
  toldNothing.remove()
  window.scrollTo(0, 0)
  await until(() => markOf($('#covered img')))

  // ---- One mark a work
  const title = $('#covered-title')
  check("A marked picture's title stays plain", kindOf(title) === null && !title.hasAttribute('data-tsundoku-tint') && !badgeBeside(title) && !title.title)
  check('The same work elsewhere keeps its mark', kindOf($('#elsewhere')) === 'link' && badgeBeside($('#elsewhere')))
  await setStyle({ images: 'none', imagesBadge: false, links: 'tint', linksBadge: true })
  check('Without marks on images, the title has its own', await until(() => kindOf(title) === 'link' && badgeBeside(title)))
  await setStyle({ images: 'outline', imagesBadge: true, links: 'tint', linksBadge: true })
  check('It stays plain again once they are back', await until(() => kindOf(title) === null && !badgeBeside(title)))

  // ---- The menu of a badge
  const clicks = []
  const heard = (event) => {
    clicks.push(event.type + event.button)
    event.preventDefault()
  }
  for (const type of ['click', 'auxclick', 'pointerdown']) document.addEventListener(type, heard)
  await until(() => markOf(covered) && !markOf(covered).style.clipPath)
  const badgeSpot = () => middleOf(badgeOf(markOf(covered)))
  await act(badgeSpot())
  check('A click on a badge opens its menu', await until(() => menuItems().map((item) => item.textContent).join() === 'Show in Folder,Open in Tsundoku,Download Again'), menu()?.textContent)
  check('The site never hears of it', clicks.length === 0, clicks.join())
  const at4 = menu() && box(menu())
  check('The menu is inside the window, beside its badge', at4 && at4.left >= 0 && at4.bottom <= innerHeight && Math.abs(at4.left - box(badgeOf(markOf(covered))).left) < 2)
  check('It follows the theme', menu() && getComputedStyle(menu()).backgroundColor === 'rgb(22, 22, 22)', menu() && getComputedStyle(menu()).backgroundColor)
  await act({ ...middleOf(menuItems()[1]), only: 'move' })
  check('The entry pointed at is highlighted', menuItems()[1]?.dataset.picked === '1' && menuItems()[0].dataset.picked === '0')
  await act(middleOf(menuItems()[0]))
  check('An entry does what it says, then the menu closes', window.__done.join() === 'showInFolder,/work/d-covered' && !menu(), window.__done.join())
  check('Nor does it hear of that', clicks.length === 0, clicks.join())

  await act(badgeSpot())
  await until(() => menu())
  await act({ key: 'Escape' })
  check('Escape closes it', !menu())
  await act(badgeSpot())
  await until(() => menu())
  await act({ key: 'ArrowDown' })
  await act({ key: 'ArrowDown' })
  await act({ key: 'Enter' })
  check('The arrows and Enter pick an entry', window.__done.at(-1)?.join() === 'openInApp,/work/d-covered', window.__done.join())
  await act(badgeSpot())
  await until(() => menu())
  await act(badgeSpot())
  await pause(200)
  check('A second click on its badge closes it', !menu())
  await act(badgeSpot())
  await until(() => menu())
  await act({ x: box(covered).right - 30, y: box(covered).top + 60 })
  check('A click elsewhere closes it, and is the site\'s', !menu() && clicks.join() === 'pointerdown0,click0', clicks.join())
  await act(badgeSpot())
  await until(() => menu())
  window.scrollBy(0, 30)
  check('Scrolling closes it', await until(() => !menu(), 1000))
  window.scrollTo(0, 0)
  await pause(200)

  clicks.length = 0
  await act({ ...badgeSpot(), button: 1 })
  await act({ ...badgeSpot(), hold: 'Control' })
  check("A middle click or one with a key held is the link's", !menu() && clicks.includes('auxclick1') && clicks.includes('click0'), clicks.join())
  badgeOf(markOf(covered)).getRootNode().host.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, clientX: badgeSpot().x, clientY: badgeSpot().y }))
  covered.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, clientX: badgeSpot().x, clientY: badgeSpot().y }))
  covered.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, clientX: badgeSpot().x, clientY: badgeSpot().y }))
  await pause(200)
  check("A site's script can't open it", !menu())

  $('#needs-you-link').scrollIntoView({ block: 'center' })
  await until(() => badgeBeside($('#needs-you-link')))
  await act(middleOf(badgeBeside($('#needs-you-link'))))
  check("A link's badge has its own menu", await until(() => menuItems().map((item) => item.textContent).join() === 'Open in Tsundoku,Retry'), menu()?.textContent)
  window.__offers = () => ({ ok: false, actions: [], theme: 'light', error: "Tsundoku isn't running" })
  await act({ key: 'Escape' })
  await act(middleOf(badgeBeside($('#needs-you-link'))))
  check('Without Tsundoku, it says so', await until(() => menu()?.textContent === "Tsundoku isn't running") && menuItems().length === 0, menu()?.textContent)
  await act({ key: 'Escape' })
  for (const type of ['click', 'auxclick', 'pointerdown']) document.removeEventListener(type, heard)
  window.scrollTo(0, 0)
  await until(() => markOf(covered))

  // ---- Popups
  const popup = $('#popup')
  popup.classList.add('open')
  await until(() => markOf(covered)?.style.clipPath)
  mark = markOf(covered)
  let at = box(popup)
  check('A popup that opens without a scroll covers the marks', mark && !showsAt(mark, at.left + 60, at.top + 60), mark?.style.clipPath)
  check('Beside it, the marks still show', mark && showsAt(mark, at.left - 10, at.top + 20) && showsAt(mark, box(covered).left + 2, box(covered).top + 2))
  const beside = markOf($('#beside img'))
  check('The other picture it covers is cut too', beside && !showsAt(beside, at.right - 20, at.top + 60) && showsAt(beside, box($('#beside img')).right - 3, box($('#beside img')).top + 3))
  await until(() => markOf($('#inside')))
  mark = markOf($('#inside'))
  check("A picture inside the popup has its own marks", mark && !mark.style.clipPath)
  popup.classList.remove('open')
  check('They come back once it closes', await until(() => markOf(covered) && !markOf(covered).style.clipPath))

  popup.style.opacity = '0'
  popup.classList.add('open')
  await pause(300)
  check("A popup that isn't visible covers nothing", markOf(covered) && !markOf(covered).style.clipPath)
  popup.style.opacity = ''
  popup.classList.remove('open')

  const scrim = $('#scrim')
  scrim.style.display = 'block'
  check('A veil over the whole page hides the marks', await until(() => itemsInSight().length === 0), itemsInSight().map((item) => `${item.dataset.kind} ${JSON.stringify(box(item))} ${item.style.clipPath}`).join(' '))
  scrim.style.display = 'none'
  check('They come back after it', await until(() => itemsInSight().length > 10))

  // ---- The browser's own dialog
  const dialog = $('#dialog')
  dialog.showModal()
  await until(() => markOf($('#dialog-img')))
  mark = markOf($('#dialog-img'))
  const host = document.querySelector('[data-tsundoku-restyle-overlay-host]')
  check('A picture in a dialog has its marks over it', mark && host.matches(':popover-open'))
  check('Marks behind the dialog stay behind', !markOf(covered))
  dialog.close()
  check('They come back once it closes ', await until(() => markOf(covered) && !document.querySelector('[data-tsundoku-restyle-overlay-host]').hasAttribute('popover')))

  // ---- Late pictures
  const late = $('#late')
  check('A picture on its way leaves its link unmarked', kindOf(late) === null)
  const added = $('#added')
  added.scrollIntoView({ block: 'center' })
  const img = document.createElement('img')
  img.src = '/pic.svg'
  added.prepend(img)
  check('A picture added later makes its link a picture', await until(() => kindOf(added) === 'media' && markOf(img)))
  check('So did one in a box kept for it', await until(() => kindOf(boxed) === 'media' && markOf(boxedImg)))
  check("Which never had the text link's", !statusesSeen.get('boxed')?.has('link'), Array.from(statusesSeen.get('boxed') ?? []).join())
  check('No text badge is left on it', !added.hasAttribute('data-tsundoku-tint') && !badgeBeside(added.querySelector('span')))
  late.scrollIntoView({ block: 'center' })
  await fetch('/release')
  check('Once loaded, a late picture gets its marks', await until(() => kindOf(late) === 'media' && markOf(late.querySelector('img'))))
  check("It never had the text link's", !statusesSeen.get('late')?.has('link'), Array.from(statusesSeen.get('late') ?? []).join())
  check('A link whose picture is missing is a text link', kindOf($('#broken')) === 'link')
  check('A link with a small icon is a text link', kindOf($('#icon')) === 'link')

  // ---- Scrolling
  const scroller = $('#scroller')
  scroller.scrollIntoView({ block: 'center' })
  scroller.scrollTop = 160
  await pause(300)
  mark = markOf($('#scrolled img'))
  check('Marks stay inside what scrolls them', mark && box(mark).top >= box(scroller).top - 0.5 && box(mark).bottom <= box(scroller).bottom + 0.5)

  const strip = $('#strip')
  strip.scrollIntoView({ block: 'center' })
  await pause(300)
  check('Marks add no scroll bar to the page', document.documentElement.scrollWidth <= layoutBefore.scrollWidth, `${layoutBefore.scrollWidth} → ${document.documentElement.scrollWidth}`)
  check('Marks make the page no longer', Math.abs(document.documentElement.scrollHeight - layoutBefore.scrollHeight) < 190, `${layoutBefore.scrollHeight} → ${document.documentElement.scrollHeight}`)

  const first = strip.querySelector('img')
  window.scrollBy(0, box(first).top - 20)
  await pause(300)
  mark = markOf(first)
  check("The page's fixed header covers the marks", mark && !showsAt(mark, box(first).left + 40, 30) && showsAt(mark, box(first).left + 1, 60), mark?.style.clipPath)

  // ---- Counting and hiding
  const count = () => Promise.all(window.__heard.map((listener) => listener({ type: 'countWorks' }))).then((answers) => answers.find(Boolean))
  const setHiding = async (hide) => {
    window.__hide = hide
    for (const listener of window.__changed) listener({ restyleHideSites: {} }, 'local')
  }
  const shown = (el) => box(el).width > 0 && box(el).height > 0
  const cells = Array.from(document.querySelectorAll('#grid .cell'))
  const inGrid = () => cells.map((cell) => (shown(cell) ? '1' : '0')).join('')
  $('#grid').scrollIntoView({ block: 'center' })
  await until(() => markOf($('#grid img')))
  const works = new Set(Array.from(document.querySelectorAll('a[href*="/work/"], a[href^="/post/d-"]')).filter((link) => link.checkVisibility()).map((link) => link.pathname))
  const downloaded = Array.from(works).filter((work) => /\/(d|r)-/.test(work)).length
  let tally = await count()
  check('Each work counts once, and only those on the page', tally.total === works.size && tally.downloaded === downloaded, `${JSON.stringify(tally)}, ${downloaded} of ${works.size}`)
  const secondAt = JSON.stringify([box(cells[1]).left, box(cells[1]).top - box($('#grid')).top])
  await setHiding(true)
  check('Hiding takes the whole cards of downloaded works away', await until(() => inGrid() === '011110'), inGrid())
  check('The grid closes up', Math.abs(box(cells[1]).left - box($('#grid')).left) < 1 && box(cells[4]).top > box(cells[1]).top + 100 === false, `${secondAt} → ${box(cells[1]).left}`)
  check('A section keeps its title', shown($('#featured h2')) && !shown($('#featured img')))
  check('In a list of a site Tsundoku doesn\'t know, only that line goes', Array.from($('#threads').children).map((line) => (shown(line) ? '1' : '0')).join('') === '011')
  check('Its cards go whole there too, with their buttons', Array.from(document.querySelectorAll('.item')).map((item) => (shown(item) ? '1' : '0')).join('') === '01')
  check('And one of its rows alone, however long', Array.from(document.querySelectorAll('.app')).map((app) => (shown(app) ? '1' : '0')).join('') === '011')
  check("A player's Next button stays", shown($('#next')) && shown($('#player button')))
  check('A card under one large link goes', !shown($('.stack')) && shown($('#stacked p')))
  check('A text keeps its words around a link', shown($('#prose')) && !shown($('#prose a')))
  check('Nothing is drawn where they were', !items().some((item) => !shown(item)) && !badgeBeside($('#grid h2')))
  const tallyHidden = await count()
  check('What is hidden still counts', JSON.stringify(tallyHidden) === JSON.stringify(tally), JSON.stringify(tallyHidden))
  window.__finished = true
  window.__heard.forEach((listener) => listener({ type: 'tsundokuRefreshStatuses', revision: 20 }))
  check('A work that finishes meanwhile is marked, and stays', await until(() => $('#done-later').dataset.tsundokuState === 'downloaded') && (await pause(200), inGrid() === '011110'), inGrid())
  tally = await count()
  check('It counts from then on', tally.downloaded === downloaded + 1, JSON.stringify(tally))
  const another = cells[5].cloneNode(true)
  for (const element of [another, ...another.querySelectorAll('*')]) for (const name of element.getAttributeNames()) if (name.startsWith('data-tsundoku')) element.removeAttribute(name)
  $('#grid').append(another)
  check('A work added to the page is hidden too', await until(() => !shown(another)))
  const reused = cells[0].querySelector('.card a')
  reused.href = '/work/u-reused'
  cells[0].querySelector('h2 a').href = '/work/u-reused'
  check('A card the site gives another work comes back', await until(() => shown(cells[0])))
  reused.href = '/work/d-g1'
  cells[0].querySelector('h2 a').href = '/work/d-g1'
  check('And goes with the first one again', await until(() => !shown(cells[0])))
  await setHiding(false)
  check('Turned off, everything is back at once', await until(() => inGrid() === '111111' && shown(another) && shown($('#prose a')) && !document.querySelector('[data-tsundoku-hidden]')), inGrid())
  check('With its marks', await until(() => markOf(cells[0].querySelector('img')) && markOf(cells[5].querySelector('img'))))
  await setHiding(true)
  check('Turned on again, it takes what finished since', await until(() => inGrid() === '011100'), inGrid())
  const style = window.__style
  await setStyle(null)
  check('Paused, nothing is hidden, nor counted', await until(() => inGrid() === '111111') && (await count()) === undefined && !document.querySelector('[data-tsundoku-hidden]'), inGrid())
  history.replaceState(null, '', '/work/d-g6')
  await setStyle(style)
  check("A work's own page keeps it", await until(() => inGrid() === '011101'), inGrid())
  history.replaceState(null, '', '/')
  await setHiding(false)
  await until(() => inGrid() === '111111')
  another.remove()

  // ---- Styles
  await setStyle({ images: 'none', imagesBadge: true, links: 'none', linksBadge: true })
  await pause(200)
  mark = markOf(first)
  check('Images can have only the badge', mark?.dataset.highlight === 'none' && mark.dataset.badge === '1' && getComputedStyle(first).opacity === '1')
  await setStyle({ images: 'outline', imagesBadge: false, links: 'dim', linksBadge: false })
  await pause(300)
  mark = markOf(first)
  check('Images can have only the outline', mark?.dataset.highlight === 'outline' && mark.dataset.badge === '0')
  check('Links without a badge need no room', !document.querySelector('[data-tsundoku-room]') && !items().some((item) => item.dataset.kind === 'link'))
  check('Links can be dimmed alone', getComputedStyle($('#sentence a')).opacity === '0.65')
  await setStyle({ images: 'none', imagesBadge: false, links: 'none', linksBadge: false })
  await pause(200)
  check('Without any style, nothing is drawn', items().length === 0 && first.closest('a').dataset.tsundokuStatus === 'downloaded')
  await setStyle(null)
  await pause(300)
  const left = document.querySelectorAll('[data-tsundoku-status], [data-tsundoku-tint], [data-tsundoku-room], [data-tsundoku-media], [data-tsundoku-following], [style*="tsundoku"]').length
  check('Turned off, nothing is left on the page', left === 0 && !document.querySelector('[data-tsundoku-restyle-overlay-host]'), left)
  return results
}
