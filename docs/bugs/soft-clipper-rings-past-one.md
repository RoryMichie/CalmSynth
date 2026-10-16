# The soft clipper rings past 1 at 4 times oversampling

At 4 times oversampling, the soft clipper's output passes 1 on bright noise: the downsampling filter rings after the clip. Found by the factory agents. A clipper meant as a ceiling should hold it, by clipping again after the filter or by a filter that does not overshoot.
