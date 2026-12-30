#!/usr/bin/env bash
# Let this repository's Google Play workflow publish without a stored key.
#
# Run once by a Google Cloud administrator, in https://shell.cloud.google.com.
# Steps already done are skipped, so rerun it after a failure. It prints
# two values for the google-play GitHub environment. Neither is a secret.
set -euo pipefail

project="${1:-bubsie-play-hellotimber}"
repository_id=1182524628 # lachieh/babytalk. The ID survives a rename.
account="play-publisher@$project.iam.gserviceaccount.com"
pool=(--project "$project" --location global)

gcloud projects describe "$project" > /dev/null 2>&1 ||
  gcloud projects create "$project" --name 'Bubsie Google Play'
gcloud services enable --project "$project" androidpublisher.googleapis.com \
  iam.googleapis.com iamcredentials.googleapis.com sts.googleapis.com

gcloud iam service-accounts describe "$account" --project "$project" > /dev/null 2>&1 ||
  gcloud iam service-accounts create play-publisher --project "$project" \
    --display-name 'Bubsie Google Play publisher'
gcloud iam workload-identity-pools describe github "${pool[@]}" > /dev/null 2>&1 ||
  gcloud iam workload-identity-pools create github "${pool[@]}" --display-name GitHub
gcloud iam workload-identity-pools providers describe bubsie "${pool[@]}" \
  --workload-identity-pool github > /dev/null 2>&1 ||
  gcloud iam workload-identity-pools providers create-oidc bubsie "${pool[@]}" \
    --workload-identity-pool github \
    --issuer-uri https://token.actions.githubusercontent.com \
    --attribute-mapping 'google.subject=assertion.sub,attribute.repository_id=assertion.repository_id' \
    --attribute-condition "assertion.repository_id == '$repository_id' && assertion.environment == 'google-play' && assertion.ref == 'refs/heads/main'"

number=$(gcloud projects describe "$project" --format 'value(projectNumber)')
github="projects/$number/locations/global/workloadIdentityPools/github"
# A new account can take a moment to accept bindings.
for attempt in 1 2 3 4 5 6; do
  gcloud iam service-accounts add-iam-policy-binding "$account" --project "$project" \
    --role roles/iam.workloadIdentityUser \
    --member "principalSet://iam.googleapis.com/$github/attribute.repository_id/$repository_id" > /dev/null && break
  [ "$attempt" -lt 6 ] || exit 1
  sleep 10
done

echo
echo "GOOGLE_PLAY_ACCOUNT=$account"
echo "GOOGLE_PLAY_IDENTITY_PROVIDER=$github/providers/bubsie"
