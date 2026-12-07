/* The captured frames side by side, each under its time. */
(async shots => {
  const imgs = await Promise.all(shots.map(async s => createImageBitmap(await (await fetch('data:image/png;base64,' + s.png)).blob())));
  const gap = 12, label = 34, w = imgs[0].width, h = imgs[0].height;
  const perRow = Math.min(imgs.length, w > h ? 3 : 6), rows = Math.ceil(imgs.length / perRow);
  const c = document.createElement('canvas');
  c.width = perRow * w + (perRow + 1) * gap; c.height = rows * (h + label + gap) + gap;
  const x = c.getContext('2d');
  x.fillStyle = '#111418'; x.fillRect(0, 0, c.width, c.height);
  x.font = '600 22px -apple-system, Helvetica, Arial, sans-serif'; x.textBaseline = 'middle';
  imgs.forEach((img, i) => {
    const px = gap + (i % perRow) * (w + gap), py = gap + Math.floor(i / perRow) * (h + label + gap);
    x.fillStyle = '#E6EDF3'; x.fillText(shots[i].label, px + 2, py + label / 2);
    x.drawImage(img, px, py + label);
  });
  return c.toDataURL('image/png').split(',')[1];
})
