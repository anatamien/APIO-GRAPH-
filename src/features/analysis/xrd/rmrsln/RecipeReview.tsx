import { Fragment } from 'react';
import './recipeTranslations';
import './rmrsln.css';

type RecipeReviewProps = {
    status: 'ready' | 'review' | 'blocked';
    issueKeys: readonly string[];
    details: readonly { labelKey: string; value: string }[];
    disabled: boolean;
    onApply: () => void;
    t: (key: string) => string;
};

export function RmrslnRecipeReview({ status, issueKeys, details, disabled, onApply, t }: RecipeReviewProps) {
    const blocked = status === 'blocked';
    const title = t('rmrs.recipe.title');
    return <section className="rmrsln-report" aria-label={title}>
        <h3>{title}</h3>
        <p role="status" className={blocked ? 'analysis-error' : 'analysis-note'}>{t(`rmrs.recipe.${status}`)}</p>
        {details.length > 0 && <dl>
            {details.map(({ labelKey, value }) => <Fragment key={labelKey}>
                <dt>{t(labelKey)}</dt><dd>{value}</dd>
            </Fragment>)}
        </dl>}
        {issueKeys.length > 0 && <ul>
            {issueKeys.map(key => <li key={key}>{t(key)}</li>)}
        </ul>}
        {!blocked && <>
            <p className="analysis-note">{t('rmrs.recipe.limits')}</p>
            <p className="analysis-note">{t('rmrs.recipe.reset')}</p>
            <button type="button" disabled={disabled} onClick={onApply}>{t('rmrs.recipe.apply')}</button>
        </>}
    </section>;
}
