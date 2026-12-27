/** Drag-and-drop payload type of a track: its path. */
export const TRACKS_DRAG_TYPE = 'application/x-prisme-tracks';

/** Has the track dragged from `row` shown under the pointer by its cover and its title, not by
 * its whole row, which would hide where it goes. */
export function showDragged(data: DataTransfer, row: HTMLElement, title: string) {
  const image = document.createElement('div');
  image.className = 'pr-dragged';
  const cover = row.querySelector('img');
  if (cover) image.append(cover.cloneNode());
  image.append(title);
  // the browser draws it as `dragstart` ends
  document.body.append(image);
  data.setDragImage(image, 0, 0);
  setTimeout(() => image.remove());
}
