import { Component, computed, inject } from '@angular/core';
import { t } from '../../../core/i18n/i18n';
import { TPipe } from '../../../core/i18n/t.pipe';
import { LibraryService } from '../../../core/services/library.service';

/**
 * How far the analysis of the music folders is, while it runs: a click on it pauses it, or
 * resumes it. Not a key to reach: the pointer only, and the focus never stays on it, so that the
 * keys of the shortcuts (Space, Enter) go where they are meant.
 */
@Component({
  selector: 'app-analysis-status',
  templateUrl: './analysis-status.html',
  styleUrl: './analysis-status.scss',
  imports: [TPipe],
})
export class AnalysisStatus {
  private readonly library = inject(LibraryService);
  protected readonly progress = this.library.progress;
  protected readonly percent = computed(() => {
    const p = this.progress();
    return p.total > 0 ? (p.done / p.total) * 100 : 0;
  });
  protected readonly title = computed(() =>
    this.progress().manualPause ? t('Resume the analysis') : t('Pause the analysis'),
  );

  protected toggle() {
    void this.library.setAnalysisPaused(!this.progress().manualPause);
  }
}
